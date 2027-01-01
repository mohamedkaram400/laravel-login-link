# Porting Research: spatie/laravel-login-link → Laravel for Rust

**Status:** Research phase — no implementation.
**Original package:** [spatie/laravel-login-link](https://github.com/spatie/laravel-login-link) (v1.6.7, MIT)
**Target framework:** [Laravel for Rust](https://laravel.com/rust) (`laravel-rust` 0.7.0, MIT)
**Target package repo:** [mohamedkaram400/laravel-login-link](https://github.com/mohamedkaram400/laravel-login-link)

Evidence labels used throughout:

- **[PHP-verified]** — read directly from the original PHP source (cloned to `/tmp/spatie-login-link`, HEAD of `main`).
- **[Rust-verified]** — read directly from the `laravel-rust` 0.7.0 crate source in the local Cargo registry (`~/.cargo/registry/src/.../laravel-rust-0.7.0/`) or from published ecosystem crates.
- **[Recommendation]** — my architectural judgment, not a fact about either codebase.
- **[Investigate]** — unresolved; must be settled before or during implementation.

---

## 1. Project overview and purpose

`spatie/laravel-login-link` solves a local-development annoyance: instead of remembering seeded test credentials, the developer renders a "Developer Login" button on the login page. Clicking it POSTs to a package-registered endpoint that logs the user in (creating the user first if needed) and redirects onward.

The package is deliberately limited to safe environments: it refuses to run outside an allowlisted environment (default `local`) and host (default `localhost`, `127.0.0.1`, `*.test`).

The goal of this project is a faithful Rust port:

1. Reproduce the PHP package's behavior and public surface (endpoint, config keys, guard semantics, redirect semantics) on Laravel for Rust.
2. Publish as a crate on crates.io.
3. Submit to the Laravel Package Port directory.

Fidelity decisions in this report follow the working rules: the PHP source is the source of truth; no invented features (explicitly: no API-token generation); the port adds nothing the original doesn't have.

## 2. How the original package works [PHP-verified]

### The runtime flow

The package registers exactly one route in its service provider:

```php
// src/LoginLinkServiceProvider.php
Route::post('laravel-login-link-login', $controller)
    ->name('loginLinkLogin')
    ->middleware(config('login-link.middleware'));   // default: ['web']
```

When that endpoint is hit, `LoginLinkController::__invoke` runs five steps:

1. **Environment guard** — `ensureAllowedEnvironment()`: reads `login-link.allowed_environments` and calls `app()->environment($allowedEnvironments)`. If the current environment is not in the list, throws `NotAllowedInCurrentEnvironment` (→ HTTP 500).
2. **Host guard** — `ensureAllowedHost($request)`: reads `login-link.allowed_hosts`; **if the config key is absent entirely, the check is skipped** (backward-compat behavior from v1.5.1/v1.5.3). Otherwise the request host is matched against every entry with `fnmatch()` (glob patterns, so `*.test` and `*host` work). No match → throws `NotAllowedInCurrentHost` (→ 500).
3. **Resolve user attributes** — `getUserAttributes()`: merges an *identifier* (see below) in front of the request's `user_attributes` array. The identifier is:
   - `key` present → `[<model key name> => key]` (key name from `getKeyName()`, normally `id`);
   - else `email` present → `['email' => email]`;
   - else none.
4. **Find or create the user** — `getAuthenticatable()`: resolves the user class (precedence, first hit wins):
   1. request `user_model`, but only if the class exists and implements `Authenticatable` (otherwise silently ignored);
   2. config `login-link.user_model`;
   3. `auth.providers.{provider}.model` where `provider` is `auth.guards.{guard}.provider` (guard defaults to **`web`**, not the default guard);
   4. none of the above → throws `InvalidUserClass` (→ 500).

   Then queries `UserClass::query()->where($attributes)->first()`. If a row is found, return it. If not and `automatically_create_missing_users` is false → throws `DidNotFindUserToLogIn` (→ 500). If true → `$class::factory()->create($attributes)` (factory defaults + attribute overrides).
5. **Log in and redirect** — `performLogin()` calls `auth($guard)->login($user)` (no password check), then `getRedirectUrl()`:
   1. request `redirect_url` if present;
   2. `route(config('login-link.redirect_route_name'))` if that config is set;
   3. otherwise `redirect()->intended()->getTargetUrl()` — the session's `url.intended` value, falling back to `/`.

The `web` middleware on the route is load-bearing: sessions (so login persists and `url.intended` works) and CSRF protection live in that group in Laravel PHP.

### The Blade component

`<x-login-link>` renders a POST form (view source `resources/views/loginLink.blade.php`):

```blade
@env(config('login-link.allowed_environments'))
    <form method="POST" action="{{ route('loginLinkLogin') }}">
        @csrf
        <input type="hidden" name="email" value="{{ $email }}">
        <input type="hidden" name="key" value="{{ $key }}">
        <input type="hidden" name="redirect_url" value="{{ $redirectUrl }}">
        <input type="hidden" name="guard" value="{{ $guard }}">
        <input type="hidden" name="user_attributes" value="{{ json_encode($userAttributes) }}">
        <input type="hidden" name="user_model" value="{{ $userModel }}">
        @include('login-link::loginLinkButton')
    </form>
@endenv
```

- Rendered **only** when the current environment is in `allowed_environments` (`@env(...)`).
- The button view uses the caller's `class` attribute, defaulting to `underline`, and prints `$label` (default **`Developer Login`** for Blade).
- Component attributes (all optional): `key`, `email`, `user-attributes` (array), `label`, `redirect-url`, `guard`, `user-model`.

### The JS/Inertia components

`resources/js/login-link.vue`, `resources/js/LoginLink.jsx`, `resources/ts/LoginLink.tsx` render a form that POSTs the same fields via Inertia's `router.post(route('loginLinkLogin'), {...})`. Differences from Blade: default label is **`Login`** (not `Developer Login`); there is no environment gate in the component itself — the README instructs gating with `$page.props.environment === 'local'`, shared via `HandleInertiaRequests`.

Note: these components post `user_attributes` as a native object, which arrives in PHP as an array — `LoginLinkRequest::userAttributes()` then calls `json_decode()` on an array, which throws in PHP 8. So `user_attributes` through the Inertia components is effectively broken upstream unless a JSON string is passed; only the Blade path (JSON-encoded string) works cleanly. The Rust port should accept both shapes (see §10).

### Plain-JS usage

The README documents that any frontend can `POST /laravel-login-link-login` with optional `email`, `key`, `redirect_url`, `user_attributes` and a CSRF token — no component needed. This is the contract that survives translation to Rust most directly (§9, F5).

## 3. Real-world usage examples [PHP-verified]

From the original README:

```blade
{{-- The canonical usage: login page, gated to local --}}
@env('local')
    <div class="space-y-2">
        <x-login-link email="admin@spatie.be" label="Login as admin"/>
        <x-login-link email="user@spatie.be" label="Login as regular user"/>
    </div>
@endenv

{{-- Other attribute combinations --}}
<x-login-link />
<x-login-link redirect-url="{{ route('dashboard') }}" />
<x-login-link key="123" />
<x-login-link :user-attributes="['role' => 'admin']" />
<x-login-link label="Click here to log in" class="underline text-red-500" />
<x-login-link guard="admin" />
<x-login-link user_model="App\\Models\\Customer" email="customer@spatie.be" />
```

```php
// config/login-link.php — published and edited by the app
'allowed_environments' => ['local'],
'allowed_hosts' => ['localhost', '127.0.0.1', '*.test'],
'automatically_create_missing_users' => true,
'user_model' => null,
'redirect_route_name' => null,
'login_link_controller' => LoginLinkController::class,
'middleware' => ['web'],
```

```php
// Inertia share, so Vue/React components can gate themselves
public function share(Request $request): array
{
    return array_merge(parent::share($request), [
        'environment' => app()->environment(),
    ]);
}
```

## 4. Complete PHP feature inventory [PHP-verified]

| # | Feature | Behavior | Inputs | Output | Security | Tests |
| --- | --- | --- | --- | --- | --- | --- |
| F1 | POST `/laravel-login-link-login` endpoint | Logs a user into the session without credentials | — | 302 redirect, or 500 on any guard failure | Route uses `web` middleware (session + CSRF); endpoint itself requires no auth | ControllerTest suite (20 tests) |
| F2 | Environment allowlist | Endpoint throws unless current env ∈ `allowed_environments` | config array | 500 `NotAllowedInCurrentEnvironment` | Primary safety gate | `will not work in the wrong environment` |
| F3 | Host allowlist with fnmatch patterns | Throws unless request host matches a `fnmatch` pattern | config array + request host | 500 `NotAllowedInCurrentHost` | Secondary safety gate; key-absent config skips check entirely | `will not work on wrong host`, `will work with pattern host` |
| F4 | Login first user | No payload → `where` with no conditions → `first()` | — | Session login + redirect | Dev-only | `will create and login a user`, `will not create a new user if one already exists` |
| F5 | Login by email | Identifier `email` → `WHERE email = ?` + first | `email` field | Session login + redirect | Dev-only | `can create a user with specific email`, `can login an existing user with a specific email` |
| F6 | Login by primary key | Identifier `key` → `WHERE <getKeyName()> = ?` + first | `key` field (posted as string; SQL coerces) | Session login + redirect | Dev-only | `can create a user with specific id`, `can login an existing user with a specific id` |
| F7 | Arbitrary user attributes | `user_attributes` (JSON string) merged with identifier; extra WHERE conditions | `user_attributes` field | Session login + redirect | Mass-assignment by design; dev-only | `can create and login a user with specific attributes`, `can create login an existing user with specific attributes`, `can create a user with both email and custom attributes` |
| F8 | Automatic user creation | Missing user → `factory()->create($attributes)` | resolved attributes | New user, logged in | Only in allowed env/host; off-switch exists | creation tests above; `can will not create a user if automatic creation is turned off` |
| F9 | Auto-creation off switch | `automatically_create_missing_users: false` → 500 when user missing | config bool | 500 `DidNotFindUserToLogIn` | Prevents surprise row creation | test above |
| F10 | Custom guard | `guard` request field / component attr → `auth($guard)->login()`; provider/model resolved from that guard's config | `guard` field | Login on that guard | Guard must exist in `auth.guards` config | `will create and login a user on a specific guard` |
| F11 | Custom user model (config) | `login-link.user_model` overrides auth-provider model | config | — | — | exercised in guard test |
| F12 | Custom user model (request) | `user_model` field, validated to implement `Authenticatable`; invalid values silently ignored | `user_model` field | — | Only classes implementing `Authenticatable` accepted | `can login an existing custom model with a specific email`, `can create and login a custom model with specific attributes` |
| F13 | Redirect to explicit URL | `redirect_url` field wins | `redirect_url` | 302 to that URL | Open redirect surface, dev-only | `can redirect to a specific url` |
| F14 | Redirect to configured route | `redirect_route_name` config | config | 302 to `route($name)` | — | `will redirect to the configured route name by default` |
| F15 | Redirect to intended URL | Default: `redirect()->intended()->getTargetUrl()` (session `url.intended`, fallback `/`) | session state | 302 | — | (implicitly, all `assertRedirect()` tests) |
| F16 | Blade component | POST form + hidden fields + CSRF + env gate; label/class overrides | component attrs | HTML | Env-gated render; CSRF token included | 10 component tests, HTML snapshots |
| F17 | Vue/React (Inertia) components | Same fields via `router.post` | props | Client-side form | No env gate in component (README: gate via shared prop) | none (untested assets) |
| F18 | Configurable controller class | `login_link_controller` config replaces the controller | config class-string | — | Extension point | (no direct test) |
| F19 | Configurable middleware | `middleware` config (default `['web']`) | config array | — | Determines session/CSRF behavior | (indirect) |
| F20 | Publishable config + views | `vendor:publish` tags `login-link-config`, `login-link-views` | — | — | — | — |

No other features exist. There is no rate limiting, no signed links, no token generation, no logout link.

## 5. Original package architecture [PHP-verified]

```
src/
  LoginLinkServiceProvider.php   package-tools provider: config file, views, Blade
                                 component alias (`login-link`), and the route
                                 (registered in bootingPackage, reading the
                                 controller class + middleware from config)
  Http/
    Controllers/LoginLinkController.php   single __invoke; 5-step flow (§2)
    Requests/LoginLinkRequest.php         FormRequest with EMPTY rules (no
                                          validation); userAttributes() JSON-decodes
    Components/LoginLinkComponent.php     Blade component: 7 optional props,
                                          renders login-link::loginLink
  Exceptions/                    DidNotFindUserToLogIn, InvalidUserClass,
                                 NotAllowedInCurrentEnvironment,
                                 NotAllowedInCurrentHost — plain Exceptions with
                                 static make()/notFound() constructors
resources/
  views/loginLink.blade.php        the form (env-gated)
  views/loginLinkButton.blade.php  the button (class override, label)
  js/login-link.vue, js/LoginLink.jsx, ts/LoginLink.tsx   Inertia components
config/login-link.php              defaults (see §3)
tests/                             Pest + Testbench; TestSupport models
                                   User/Admin/Customer, factories, TestCase that
                                   sets user_model + allowed_environments=testing,
                                   creates sqlite schema, and adds two named routes
```

Registration relies on `spatie/laravel-package-tools` (`hasConfigFile()`, `hasViews()`, `loadViewComponentsAs('')`) and Laravel auto-discovery (`extra.laravel.providers` in composer.json).

## 6. Dependencies and their purposes [PHP-verified]

**Runtime:**

| Dependency | Constraint | Purpose | Port impact |
| --- | --- | --- | --- |
| PHP | ^8.3 | — | none (Rust MSRV — framework requires 1.99) |
| spatie/laravel-package-tools | ^1.9.2 | config/views/component/route registration boilerplate | replaced by the Rust package registration mechanism (§11) |
| illuminate/contracts | ^11.0 \| ^12.0 \| ^13.0 | `Authenticatable` contract (the only Laravel API the source imports) | replaced by the Rust `Authenticatable` trait |

**Dev:** orchestra/testbench (app harness), pest + pest-plugin-laravel (test runner/assertions), spatie/pest-plugin-snapshots + phpunit-snapshot-assertions (HTML snapshots), php-cs-fixer, laravel-ray.

**Support matrix (CI):** PHP 8.3–8.6 × Laravel 12/13.

**Version history highlights** (changelog): v1.5.0 added host verification; v1.5.1/1.5.3 made missing `allowed_hosts` key skip the check; v1.6.3 added `*.test` default; v1.6.0 added request-level `user_model`; v1.6.7 deferred Blade component registration. The port targets v1.6.x behavior.

**License:** original is MIT (copyright spatie) — porting with attribution is permitted. ✅ [PHP-verified]

## 7. Authentication and security analysis [PHP-verified]

**Threat model.** The endpoint authenticates *anyone, as anyone, without credentials*. Its safety rests entirely on two config-driven gates:

1. **Environment gate** (default `['local']`). Checked first. In Laravel PHP, `app()->environment()` reads `APP_ENV`. Miss → 500 before any user resolution. Also gates the Blade component's rendering (`@env(...)`), so the button isn't even visible outside allowed envs.
2. **Host gate** (default `['localhost', '127.0.0.1', '*.test']`). `fnmatch` glob on the request's Host header. Note `Host` is client-controlled in raw HTTP; the real protection is that these hosts don't resolve to the deployment. The port must keep both gates and their order.

**Residual risks the original accepts (and why):**

- **Mass assignment via `user_attributes`** — arbitrary column => value pairs become WHERE conditions and factory create attributes. On a dev machine this is the feature; in production it would be a vulnerability (e.g., `user_attributes` querying `role=admin`). The gates are the mitigation.
- **Open redirect via `redirect_url`** — unchecked. Dev-only exposure; the port keeps the behavior but documents it.
- **No authentication on the endpoint** — by design.
- **CSRF** — the route inherits the `web` group's `VerifyCsrfToken`; the Blade form embeds `@csrf`. Pest tests skip CSRF because Laravel's `VerifyCsrfToken` bypasses itself under `runningUnitTests()`. The Rust port must decide the equivalent (§8, §14).
- **500-on-refusal** — all guard failures throw, producing HTTP 500 with exception messages that name the allowed values (e.g. "The host should be one of: …"). The port should reproduce the semantics (500) and the messages.

**Framework-side protections worth noting [Rust-verified]:** session login regenerates the session ID (`Auth::login` "gets a new ID to prevent session fixation"); password columns use `PasswordHash` which `#[model]` refuses to serialize unless `#[serde(skip)]`.

## 8. Laravel for Rust capabilities

**Framework identity [Rust-verified].** `laravel-rust` 0.7.0 (crates.io; repo `laravel/rust-framework`; docs bundled in the crate under `docs/`). Umbrella crate re-exporting ~14 internal crates (`laravel_core`, `laravel_http`, `laravel_database`, …). Built on Tokio + Axum, edition 2024, `rust-version = "1.99"`, MIT. Default features: `inertia`, `minijinja` (Jinja-syntax templates). Optional: `database` (+ `-mysql`/`-postgres`/`-sqlite`), `redis`, `ses`, `sqs`, `search`, `opentelemetry`, … A package ecosystem exists on crates.io (`laravel-*` third-party ports; `spatie-laravel-*` ports by Spatie, December 2026 — login-link is **not** among them).

Every API below was read from the 0.7.0 source in the local registry. File paths are relative to the crate root.

### 8.1 Authentication [Rust-verified]

- `Authenticatable` trait — `src/auth/mod.rs:20-25` doc: associated `Id` type, `auth_id()`, `auth_password()`, `remember_token()`. Derived on models: `#[model] #[derive(Authenticatable)]` (`docs/factories.md:50-63`).
- `UserProvider` trait — `find(&id)`, `find_for_login(&str)`, `find_by_email(&str)`, `update_password`, `update_remember_token` (`src/auth/mod.rs:26-33`).
- `model::Users<M>` — the model-backed provider (`laravel-rust-database` `src/model/users.rs:77-185`). Generic bound: `M: Model + Authenticatable<Id = M::Key> + DerivedAuthenticatable`. Finds by key; by the `email` field (or `#[auth(username)]`-marked field — a model with neither does not compile). Registration: `laravel::Application::configure().with_auth(|auth, _| { auth.session::<model::Users<User>>(); })`.
- `Auth<U>` guard — `laravel-rust-http` `src/auth/guard.rs`: `user() -> Result<Option<U>>` (:567), `check() -> Result<bool>` (:636), `id() -> Result<Option<U::Id>>`, `login(&user) -> PendingLogin` (:726; await-able, `.remember(bool)`, regenerates session ID against fixation; requires a session guard for `U` — i.e. a route in the `web` group — else 500), `attempt(login, password)` (:742, throttled 5/min), `logout()` (:778).
- Guards are **typed per user model**, not string-named: `Definition<U>` / `Auth<U>`; multiple guards = multiple user types, each registered via `auth.session::<model::Users<Admin>>()` etc. There is no `auth('admin')`-style runtime string lookup in the public API. **[Investigate]** whether the type-erased `Registry`/`ErasedGuard` (`src/auth/guard.rs:66-100`, `src/auth/mod.rs` exports) permits a runtime guard-name → guard lookup that a faithful `guard="admin"` request field needs.
- Handler access: `Auth<U>` implements Axum's `FromRequestParts`/`OptionalFromRequestParts` (`src/auth/guard.rs:18-19`), so handlers take `auth: Auth<User>` as a parameter.
- Intended URLs: the `Authenticate` middleware stores the visited URL in the session under `url.intended` when redirecting a guest to login (`src/auth/middleware.rs:189,629`; `src/auth/mod.rs:205` — same key name as Laravel PHP). `Redirect::intended(fallback_handler, params)` pulls and consumes it (`src/auth/redirect.rs:29-40`), falling back to the given **route handler** rather than a URL string.

### 8.2 Models and user lookup [Rust-verified]

- `#[model]` attribute macro — `docs/models.md:56-79,104-137`: struct fields map to typed columns; table name = pluralized snake_case struct name (override `#[model(table = "…")]`); key = `id` field (override `#[key]` on another field); column rename `#[column("is_admin")]`; generates `Clone, Debug, Serialize`, `query`, `find`, `create`, `update`, `delete`, and a typed column constant per field.
- Keys: integer types are database-assigned auto-increment; `Uuid`/`Ulid` generated; `String` must be supplied (`docs/models.md:139-149`).
- Queries: `User::query().filter(User::email.eq(v)).first().await? -> Option<User>`; `first_where(cond)`; `find(key)`; `count()` (`docs/models.md:400-575`). Typed columns are compile-time checked; conditions combine with `&`, `|`, `!`.
- **Runtime-string conditions exist**: `col("users.email").eq(value)` — the framework's own provider uses exactly this for generic lookups (`src/model/users.rs:195-203`), and `Meta<M>` exposes `table`, `key: Column<M, M::Key>` (with `.name()`), and `columns: &'static [Field<M>]` (`laravel-rust-database` `src/model/mod.rs:150-178`) so a generic function can validate an attribute name against the model's real columns and build conditions at runtime.
- Find-or-create: `User::first_or_create(User::email.eq(email), create!(User { name, password, .. })).await?` — `eq` values from the condition are copied into the create automatically; `..` defers the required-columns check for dynamic supplies (`docs/models.md:1081-1131`).
- Dynamic create values: `Assignments<M>` with `__set(column, value)` is public but `#[doc(hidden)]` (`laravel-rust-database` `src/model/write.rs:364-440`); bulk raw insert with hydration: `db::table(...)...insert_returning_as::<T>` (`src/db/query.rs:593-631`). Either can implement "factory defaults + runtime attribute overrides," with tradeoffs on timestamps/password hashing (**[Investigate]** exact write path; see §10/F7).
- Factories: `#[factory(User)]` unit struct + `definition(fake: &mut Faker) -> impl IntoCreate<User>` returning a `create!` expression; `User::factory().create().await`; overrides via `create!(User::factory() { email: … })`; faker with `unique()`; factory `state()` hooks (`docs/factories.md:65-86,206-229`). ⚠️ Factory overrides are compile-time typed — they cannot take runtime attribute maps (F7 impact).
- Fill structs: `#[laravel::input(fills = Post)]` / `#[derive(Fill)] #[fills(Post)]` — explicit per-form writable columns with `..input` in `create!` (`docs/models.md:911-1013`) — compile-time, not runtime-dynamic.

### 8.3 HTTP routing and controllers [Rust-verified]

- Routes register against handlers: `route.get("/users/{user}", async |user: User| …)` (`docs/routing.md:49`); POST equivalent `route.post(path, handler)`.
- **Routes have no string names.** Links are generated from the handler: `route!(users::show, 1)? -> "http://localhost/users/1"` (`docs/routing.md:341-364`). PHP's `route('loginLinkLogin')` has no direct equivalent; the stable contract is the URI itself.
- Route model binding, groups, scoped bindings exist (`docs/routing.md`).
- CSRF: `VerifyCsrfToken`-equivalent protection exists; in templates `csrf_field()` renders the hidden `_token` field, `csrf_token()` the raw token; URIs can be excluded (`docs/csrf.md:50-54,85`). **[Investigate]** exact middleware-group composition of `web` and whether POST without session/token yields 419 semantics.

### 8.4 Configuration, environment, redirects, views

- Typed config sections with application-over-package precedence: packages set defaults via `config_defaults(T)` / `config(|config, env| …)`; apps override in `with_config`; values read via `config.section::<T>()` (`spatie-laravel-package-tools` `src/package.rs:57-67`, `tests/package.rs:43-77`). **[Investigate]** whether a string-keyed lookup akin to PHP `config('login-link.allowed_environments')` also exists for non-typed values.
- Environment: `Env` type in `laravel::config`; test code uses `Application::configure().replace_env(Env::default())` and `.with_env("KEY", "value")` (`spatie-laravel-package-tools` `tests/package.rs:93-100`). **[Investigate]** the exact API for "current environment name" and membership check (PHP `app()->environment(['local'])`).
- Redirects: `Redirect::to(url)`, `Redirect::route(handler, params)`, `Redirect::back()`, `Redirect::intended(handler, params)` (§8.1). ✅ verified in `src/auth/redirect.rs` + `docs/models.md:1295` (`Redirect::back()`).
- Templates: minijinja-based (Jinja syntax), with layouts/components/escaping, `csrf_field()` (`docs/csrf.md:50`); package views registered namespaced with embedded sources (`spatie-laravel-package-tools` `src/package.rs:106-111` — `views(namespace, source)` via `laravel::embed!`). **[Investigate]** component-with-attributes equivalent for the `<x-login-link>` surface.

### 8.4a Environment detection [Rust-verified]

- `laravel::config().app.env` → `Environment` enum — `Local | Testing | Staging | Production | Other(String)` (`laravel-rust-core` `src/config/app.rs:107-142`), with `as_str()` (returns the `APP_ENV` spelling) and `is_local()`. Default when unset: `Production`. Tests always run in `testing` (`docs/configuration.md:44-66`). Arbitrary names (`other-environment` in the original's test) parse as `Other(String)`, so comparing `env.as_str()` against the configured allowlist reproduces PHP's `app()->environment($allowed)` membership check exactly.

### 8.4b Sessions [Rust-verified]

- `Session` is a public handler extractor; `session: Session` parameter (fails with a server error on routes without `StartSession`, i.e. the `api` group); `request.session() -> Result<&Session>` as the safe variant (`docs/session.md:133-140`).
- `session.get::<T>(key)`, `session.put(key, value)`, `session.pull::<T>(key)` are public (`laravel-rust-http` `src/session/mod.rs:151,199,207`; `docs/session.md:168-171`). The intended-URL key `url.intended` is a `pub(crate)` const (`src/auth/mod.rs:205`), so a package reads it by the literal string — functional but slightly fragile (**[Investigate]** §18).

### 8.5 Middleware [Rust-verified]

- The `web` group carries `EncryptCookies`, `StartSession`, `PreventRequestForgery` (CSRF); global middleware includes `TrimStrings`, `ConvertEmptyStringsToNull`, `TrustHosts`, `SecurityHeaders` (`docs/middleware.md:288-306`). `PreventRequestForgery` is excluded per-route with `without_middleware::<PreventRequestForgery>()` (:213-230).
- Applications register routes in `src/routes/web.rs` (web group) / `api.rs`; packages register into a group explicitly: `app.routing().web(|route| route.post(...))` (`docs/packages.md:386-403`). There is **no per-route middleware array** as in PHP — group membership is fixed at registration.

### 8.6 Request input [Rust-verified]

- `request.host()`, `request.url()`, `request.full_url()`, `request.ip()` (`docs/requests.md:59-79`).
- Typed input: `#[laravel::input] struct` + `request.parse()?` reads **both** form-encoded and JSON bodies, coercing text to field types; `Option<T>` fields for omitted/null values; nested fields supported (`docs/requests.md:199-235`). Parse failures produce `InvalidInput` → redirect-back/422 — the port's fields are all optional, so a well-formed request can't fail parsing. Global middleware trims strings and converts empty strings to `null` (:230-233) — matches PHP's `ConvertEmptyStringsToNull` behavior the original relies on implicitly.
- Framework-level CSRF tests note: the test client marks requests same-origin so CSRF allows them through (`docs/testing.md:180-181`) — the analog of PHP's `runningUnitTests()` bypass.

### 8.7 Views and components [Rust-verified]

- Templates are Jinja (MiniJinja) `.html` files; auto-escaping; auto-available `app_name`/`app_url`; `view("namespace::template", data! { … })` renders (`docs/templates.md:38-60`; `docs/views.md`).
- **Macro components** with keyword arguments + defaults are the component system (`docs/templates.md:380-406`); `attrs={}` maps plus `attributes(attrs).merge(class=…)` / `has(name)` / `get(name)` reproduce Blade's `$attributes` bag (:414-472).
- `csrf_field()` renders the hidden `_token` input; `csrf_token()` the raw token (`docs/templates.md:616-627`); a template `route(handler_path, params)` helper exists for link generation (:630-641).
- Packages embed views with `laravel::embed!("resources/views")` and register a namespace; apps override package views at `resources/views/vendor/<namespace>/<file>` (`docs/packages.md:430-452`). No `minijinja` feature needed in the package's `[dependencies]` (the app supplies the engine); enable it in `[dev-dependencies]` for the package's own tests.

### 8.8 Package registration [Rust-verified]

- A package is a plain library crate depending on `laravel-rust` with **`default-features = false`** (feature unification would otherwise force Inertia/MiniJinja onto installers) — `docs/packages.md:37-53`. Enable only what's used: `database` for models.
- Native `ServiceProvider` trait with four optional hooks, run in order: `providers`, `config(&mut Config, &Env)` (package defaults; application config runs afterward and wins), `register(&mut Registrar)` (final config readable; binds routes/views/middleware/services), `boot(&Container)` (`docs/packages.md:54-95`).
- `Registrar` builders mirror `src/app.rs`: `routing()`, `middleware()`, `views()`, `events()`, `commands()`, `errors()`, … (`docs/packages.md:96-117`).
- **Package config**: derive `Section` on a public struct with `#[env("VAR", default = …)]` fields; register via `config.discover(env!("CARGO_CRATE_NAME"), env)` or `config.set(..)`; applications override per-field with `config.section_mut::<PackageConfig>()` (`docs/packages.md:289-333`).
- **"Packages cannot register authentication guards; only the application registers guards via `with_auth`"** (`docs/packages.md:114`). The port's endpoint therefore always authenticates against guards the host app registered — as in PHP, where the app owns `config/auth.php`.
- Reference implementations of this structure: `spatie-laravel-package-tools` 0.1.11 (`src/package.rs` — a `Package<P>` builder over the same primitives: `config_defaults`, `views(namespace, source)`, `routes(closure)`) and `spatie-laravel-honeypot` (middleware + config package).

### 8.9 Testing infrastructure [Rust-verified]

- `#[laravel::test]` boots an isolated application per test (parallel-safe): `app.get("/path").await.assert_ok()`; requests go through the full middleware/routing stack without a network port (`docs/testing.md:39-96`).
- Package test harness (the Testbench equivalent): `configure()`/`create()` helpers in `tests/package.rs` using `Application::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_providers(|p| p.add(MyServiceProvider))` + `#[laravel::test(app = create)]`; `.with_envs([...])` / `.with_env(...)` for per-test env; `.refresh_database()` for DB tests (`docs/packages.md:693-780`, `docs/testing.md:111-169`).
- Requests: `app.post("/laravel-login-link-login").form([("email", "…")]).await` (browser-like form) or `.json(json!({...}))`; `.from("/login")` sets Referer; `.acting_as(&user)` authenticates a request; `follow_redirects()` (`docs/testing.md:171-405`).
- Assertions: `assert_redirect()`, `assert_redirect_to(path)`, `assert_redirect_to_route(handler, params)`, `assert_status(500)` / `assert_internal_server_error()`, `assert_ok()`, `assert_see("…")`, `assert_header(...)` (:409-537); auth-state assertions `assert_authenticated`, `assert_authenticated_as(&user)`, `assert_guest` (:332-370).
- Database: `refresh_database()`; `User::factory().create()`; `app.assert_model_exists(&user)`, `assert_model_missing(&user)` (`docs/models.md:1663-1689`; `docs/testing.md:746-884`). Auto-increment keys keep advancing across tests — assert against returned keys, not hardcoded ids (:1687).
- Errors: handlers returning `Err(...)` render framework error responses; `laravel::abort_if(cond, status)` exists (`docs/models.md:1566`; `docs/errors.md`). **[Investigate]** exact 500-body/redirect semantics for a plain `Err` from a web POST.

## 9. PHP-to-Rust feature comparison

Classifications: **Direct** (maps 1:1), **Adapted** (achievable; semantics preserved, mechanism differs), **Partial** (core works; a sub-behavior has no equivalent), **N/A** (not applicable to a Rust crate), **Blocked** (no path without framework changes).

| # | PHP feature | Classification | Rust mechanism (evidence) | Fidelity notes |
| --- | --- | --- | --- | --- |
| F1 | POST `/laravel-login-link-login` | **Direct** | `app.routing().web(\|route\| route.post("/laravel-login-link-login", handler))` (§8.5, §8.8) | Same URI; web group gives session+CSRF like PHP's `middleware => ['web']` |
| F2 | Environment allowlist | **Direct** | `laravel::config().app.env` + `.as_str()` membership check (§8.4a) | `Other(String)` supports arbitrary names; tests run in `testing` like testbench's default |
| F3 | Host allowlist + fnmatch patterns | **Adapted** | `request.host()` (§8.6) + glob matcher crate for `*`/`?` patterns (§13) | Same semantics; `TrustHosts` global middleware may interact (**[Investigate]** §18) |
| F4 | Login first user | **Direct** | `M::query().filter(…)….first()` with no conditions (§8.2) | — |
| F5 | Login by email | **Direct** | typed `User::email.eq(v)` or runtime `col("email")` (§8.2) | — |
| F6 | Login by primary key | **Adapted** | `M::META.key` + `col(key).eq(parsed)` (§8.2) | PHP posts `key` as string and lets SQL coerce; Rust parses the string to the key type (`i64`/`Uuid`); unparseable → treated as no match (a hair stricter than MySQL coercion, identical outcome: no login) |
| F7 | Arbitrary `user_attributes` | **Adapted** | validate names against `M::META.columns`, build `col(name).eq(value)` conditions (§8.2; the framework's own provider does this at `src/model/users.rs:195-203`) | Creation with dynamic values has an open design choice (**[Investigate]** §10, §18) |
| F8 | Auto-create missing user | **Adapted** | typed path: factory + `create!`/`first_or_create` (§8.2); dynamic-attribute creation: §18-R2 | Factory defaults + typed overrides are compile-time; runtime overrides need the raw/`Assignments` path |
| F9 | Auto-creation off switch | **Direct** | config section bool (§8.8) | — |
| F10 | `guard` request field | **Partial** | guards are typed (`Auth<U>`), app-registered; no runtime string lookup in public API (§8.1, §8.8) | Proposed: app-filled model/guard registry in the port so one endpoint serves several guards (**§11.3, decision D2**) |
| F11 | `user_model` config key | **Adapted** | no string→class resolution at runtime; the type is chosen where the route is wired (**§11**) | PHP resolves a class-string at runtime; Rust resolves the type at compile time at the registration site |
| F12 | `user_model` request field | **Partial** | same as F10 — needs a name→type registry to keep the request-level behavior | Same decision D2 |
| F13 | `redirect_url` request field | **Direct** | `Redirect::to(url)` (§8.4) | — |
| F14 | `redirect_route_name` config | **Adapted** | no string route names; config section stores a **path/URL** instead (§8.3) | Semantics shift "route name" → "path"; decision **D3** |
| F15 | Redirect to intended URL | **Adapted** | session `url.intended` is set by the framework's Authenticate middleware (§8.1); port reads it via `session.pull("url.intended")` (§8.4b) and falls back to `Redirect::to("/")` like PHP's `intended()` default | Key const is pub(crate) — string-literal use flagged (§18-R4) |
| F16 | Blade component | **Adapted** | package-shipped Jinja **macro component** in the package's view namespace; kwargs + `attrs`/`merge` for class override; `csrf_field()`; env gate inside the template needs the allowed-envs list (§8.7) | Import syntax differs (`{% from "laravel_login_link::login-link" import login_link %}`); env-gate data path **[Investigate]** §18-R5 |
| F17 | Vue/React Inertia components | **N/A** | JSX/`.vue` assets can't ship meaningfully in a Rust crate | The endpoint stays fully usable from Inertia/any JS via plain POST (the original's own "Usage with Js" path); README documents it |
| F18 | `login_link_controller` config | **Adapted** | the port exposes a `pub` generic handler; the app that wants a custom flow registers its own route to its own handler (§11) | Equivalent extension point, different mechanism |
| F19 | `middleware` config key | **Partial** | no per-route middleware arrays; the route is registered into the fixed `web` group (§8.5) | PHP lets an app strip session/CSRF per config; in Rust the app customizes the group itself, globally |
| F20 | Publishable config/views | **Adapted** | typed config section overrides (`section_mut`) + views overridable at `resources/views/vendor/<ns>/<file>` (§8.7, §8.8) | No `vendor:publish` needed — defaults live in code, overrides in `src/app.rs` |

## 10. Unsupported or incompatible functionality

1. **String-named routes** (`Route::name('loginLinkLogin')`, `route('loginLinkLogin')`). Routes are identified by handler functions (§8.3). The stable public contract becomes the **URI** `/laravel-login-link-login` — which the original README already documents for plain-JS usage, so no consumer-visible behavior is lost.
2. **Runtime class-string resolution** — `guard` → `auth.guards.{guard}.provider` → `auth.providers.{provider}.model`, and the request `user_model` class-string. Rust has no runtime class registry; guards are typed and app-registered (§8.1). Feasible adaptation: a small app-filled registry (§11.3) — **decision D2**.
3. **`middleware` config key** (F19) — no per-route middleware arrays; documented limitation.
4. **Runtime-typed factory overrides** — `create!(User::factory() { … })` field names are compile-time. The dynamic-attribute creation path (F7/F8) must use runtime value assignment; the mechanism exists (`Assignments::__set`, `db::table(...).insert_returning_as::<M>()`) but is `#[doc(hidden)]`/raw, so the exact write path (timestamps, password hashing, factory defaults interplay) is **[Investigate]** during implementation (§18-R2).
5. **JS/Inertia component files** (F17) — not shippable from a Rust crate; superseded by the documented plain-JS POST contract.
6. **Upstream quirks — port decisions:**
   - `user_attributes` posted as a native object (the Inertia components' shape) throws in PHP 8 (`json_decode(array)`); the Rust port will **accept both** a JSON string and a JSON object (fixes the upstream edge case; Blade default behavior unchanged).
   - PHP `fnmatch` also supports `[seq]` character classes; the recommended matcher covers `*`/`?` (covers all default keys and documented patterns). If someone relies on `[seq]`, that's a documented limitation.
   - PHP `key='123'` relies on SQL string→int coercion; Rust parses explicitly (identical outcome, §9/F6).

## 11. Proposed Rust package architecture **[Recommendation]**

### 11.1 Crate layout

```
laravel-login-link/                  # crate name — decision D1
├── Cargo.toml                       # laravel-rust default-features=false, features=["database"]
├── rust-toolchain.toml              # MSRV 1.99 (framework requirement)
├── build.rs                         # println!("cargo:rerun-if-changed=resources/views")
├── src/
│   ├── lib.rs                       # re-exports; #![doc = include_str!("../README.md")]
│   ├── config.rs                    # #[derive(Section, Clone)] LoginLinkConfig
│   ├── provider.rs                  # LoginLinkServiceProvider<M>: config + route + views
│   ├── controller.rs                # the 5-step flow, generic over M
│   ├── input.rs                     # #[laravel::input] LoginLinkInput (all-optional fields)
│   ├── attributes.rs                # identifier/attribute resolution → conditions + values
│   ├── registry.rs                  # (decision D2) name → user-model/guard dispatch table
│   └── errors.rs                    # the four error types with PHP-identical messages
├── resources/views/
│   └── login-link.html              # macro component (form + csrf_field + env gate)
├── tests/
│   ├── common/mod.rs                # configure()/create() app factory + migrations + factories
│   ├── controller.rs                # ports LoginLinkControllerTest (20 tests)
│   ├── component.rs                 # ports LoginLinkComponentTest (10 snapshot tests)
│   └── provider.rs                  # ports LoginLinkServiceProviderTest equivalent
├── docs/                            # _index.md, installation-and-setup.md, usage.md, …
├── README.md  CHANGELOG.md  LICENSE.md
└── .github/workflows/ci.yml
```

### 11.2 Core design

- **Generic over the user model** — the controller is `pub async fn login<M>(...)` where
  `M: Model + Authenticatable<Id = M::Key> + DerivedAuthenticatable + Clone` (bounds mirroring `model::Users<M>`, §8.1). This is the direct analog of "any class implementing `Authenticatable`".
- **Provider generic over M too** — `LoginLinkServiceProvider<M>` registers the route pointing at `controller::<M>` and the view namespace, reading `LoginLinkConfig` in `register`. The app picks the model by the provider it instantiates — the compile-time equivalent of PHP's `user_model`/auth-provider resolution (F11).
- **Config section** mirrors the PHP file field-for-field:
  `allowed_environments: Vec<String>`, `allowed_hosts: Vec<String>`, `automatically_create_missing_users: bool`, `redirect_target: Option<String>` (D3 rename of `redirect_route_name`), `register_route: bool` (lets an app replace the controller, F18) — each with `#[env("LOGIN_LINK_…")]`.
- **Errors** — four public types with the PHP messages verbatim; returned as `Err` so the framework renders 500s (§8.9).
- **View** — one namespaced macro component reproducing the Blade markup (form, hidden fields incl. JSON-encoded `user_attributes`, `csrf_field()`, `attributes(attrs).merge(class="underline")`, label default `"Developer Login"`).

### 11.3 The guard/user_model registry (decision D2)

To preserve the request-level `guard` and `user_model` fields (F10/F12) on a **single** endpoint, the provider can hold a static dispatch table the app fills:

```rust
// app side, once:
laravel_login_link::models! {
    ("web", "App\\Models\\User") => User,
    ("admin", "App\\Models\\Admin") => Admin,
}
```

The controller looks the request's `guard`/`user_model` strings up in the table and calls the typed controller with the right `M`; unknown names produce the PHP-equivalent errors. Without D2, `guard`/`user_model` request fields are simply ignored (or error), and apps wire one endpoint per model.

### 11.4 Request flow (Rust)

```
POST /laravel-login-link-login          (web group: session + CSRF)
  └─ controller::<M>
       ├─ env guard:      config().app.env.as_str() ∈ allowed_environments?
       ├─ host guard:     request.host() matches allowed_hosts (glob)?
       ├─ parse input:    LoginLinkInput (all Option fields)
       ├─ resolve attrs:  key→META.key / email→"email" merged before user_attributes
       ├─ find-or-create: typed first() / factory or dynamic create (F7 path)
       ├─ login:          Auth<M>::login(&user)  (session regen, events)
       └─ redirect:       redirect_url → redirect_target → intended → "/"
```

## 12. Proposed public API and usage examples **[Recommendation]**

**Consumer's `Cargo.toml`:**

```toml
[dependencies]
laravel-login-link = "0.1"
```

**Consumer's `src/app.rs`:**

```rust
use app::models::User;
use laravel::Application;
use laravel_login_link::{LoginLinkConfig, LoginLinkServiceProvider};

Application::configure()
    .with_auth(|auth, _| {
        auth.session::<laravel::model::Users<User>>();   // app owns guards, as in PHP
    })
    .with_providers(|providers| {
        providers.add(LoginLinkServiceProvider::<User>::default());
    })
    .with_config(|config, _| {
        config.section_mut::<LoginLinkConfig>().allowed_hosts =
            vec!["localhost".into(), "myapp.test".into()];
    });
```

**Consumer's login template:**

```jinja
{% from "laravel_login_link::login-link" import login_link %}

{% if app.environment_is("local") %}   {# or the component gates itself — §18-R5 #}
    {{ login_link(email="admin@spatie.be", label="Login as admin") }}
    {{ login_link(email="user@spatie.be", label="Login as regular user") }}
{% endif %}
```

**Plain JS / Inertia (unchanged contract):**

```js
fetch('/laravel-login-link-login', {
    method: 'POST',
    headers: { 'X-CSRF-TOKEN': csrf, 'Content-Type': 'application/json' },
    body: JSON.stringify({ email: 'admin@spatie.be', redirect_url: '/dashboard' }),
});
```

**Package-internal sketch (controller core):**

```rust
pub async fn login<M>(auth: Auth<M>, request: Request, session: Session) -> Result<Redirect>
where
    M: Model + Authenticatable<Id = M::Key> + DerivedAuthenticatable + Clone,
{
    ensure_allowed_environment()?;
    ensure_allowed_host(&request)?;
    let input: LoginLinkInput = request.parse()?;
    let user = find_or_create_user::<M>(&input).await?;   // Err = the four PHP errors
    auth.login(&user).await?;
    Ok(redirect_after_login(&request, &session, &input))
}
```

*(`Auth<U>` implements `FromRequestParts` publicly — `laravel-rust-http` `src/auth/guard.rs:409` — so the handler receives it as an extractor; the `of()` constructor is `pub(crate)`. `Request` must be the handler's last argument per `docs/requests.md:40-45`. Illustrative signatures; exact plumbing settled in implementation phase 2.)*

## 13. Dependency recommendations **[Recommendation]**

| Dependency | Version | Role | Notes |
| --- | --- | --- | --- |
| `laravel-rust` | 0.7.0, `default-features = false`, `features = ["database"]` | the framework | `database` required (models are intrinsic to this package — simpler than package-tools' optional gating, justified because nothing here works without models). `minijinja` **not** enabled in `[dependencies]` (app supplies the engine; `docs/packages.md:447-452`) |
| `wildmatch` (or hand-rolled fnmatch subset) | 2.x | `fnmatch`-style `*`/`?` glob for `allowed_hosts` | tiny, zero-dep; avoids pulling `glob`'s path semantics. [Recommendation]; could be avoided entirely with ~20 lines of matcher code — decide in phase 2 of the roadmap |
| `[dev-dependencies] laravel-rust` | same, `features = ["database-sqlite", "minijinja"]` | test harness | mirrors `docs/packages.md:693-700` |
| `tokio` | 1.x, `macros`/`rt` (if `#[laravel::test]` needs it — package-tools includes it) | test runtime | verify whether `#[laravel::test]` brings its own runtime |
| `serde`/`serde_json` | 1.x | `user_attributes` JSON handling | serde already transitively required by input structs |
| `thiserror` | 2.x (optional) | error types | or plain `impl Display`; prefer zero extra deps — match framework error idioms ([Investigate] `laravel::Error`) |

Version policy note: Spatie ports use wide ranges (`>=0.3.0, <1.0`); `laravel-mfa` pins `=0.7.0`. Given 0.x minors are breaking in Cargo semver, **D5** proposes `>=0.7.0, <0.8.0`.

## 14. Testing strategy **[Recommendation]**

Port the Pest suite 1:1 into `tests/` with the shared `configure()`/`create()` factory (§8.9):

- **Fixture app**: providers add `LoginLinkServiceProvider::<User>`; `with_auth` registers `model::Users<User>` (+ `Admin` for the guard test, D2 pending); `.refresh_database()`; embedded test migrations create `users`/`admins`/`customers` (mirroring `TestCase::setUpDatabase`); test-local `#[factory]` definitions mirror `UserFactory`/`AdminFactory`/`CustomerFactory` (faker defaults, `role` column included).
- **Host app routes** registered in the factory (`/` home, `/custom-url` named target) mirroring `setupRoutes()`.
- **Controller tests** (20 cases): `app.post("/laravel-login-link-login").form([...]).await` → `.assert_redirect()` / `.assert_redirect_to("custom-url")` / `.assert_internal_server_error()`; auth state via `.assert_authenticated_as(&user)` / `.assert_guest()`; row counts via `User::query().count()`; config variants via dedicated app factories (`#[laravel::test(app = create_with_env_off)]`) using `.with_config(...)` or `#[env]` vars; wrong-environment test via `.with_env("APP_ENV", "production")`.
- **Component tests**: render the macro through a test-only route returning the component HTML (minijinja enabled in dev-deps), assert structural fragments (form action, hidden inputs, default label/class) — replacing PHP's HTML snapshots with targeted assertions to avoid brittle whitespace diffs.
- **Provider test**: assert the package route exists and the view is overridable via the vendor-namespace convention; assert the app does not need the minijinja feature to compile against the package (CI compile check).
- Unknown-at-research-time items: varying the Host header in the test client (F3 tests), CSRF-negative testing (§15) — **[Investigate]**, resolved in roadmap phase 1 (see §17).

## 15. Security testing strategy **[Recommendation]**

The test suite must prove the package *refuses* to work everywhere except the allowed dev bubble:

1. **Environment negatives**: each non-allowed env (`production`, `staging`, arbitrary `Other`) → 500, `assert_guest`, no row created; allowed env → works.
2. **Host negatives**: disallowed host → 500 + guest; pattern match positive (`*.test`, `*host` mirroring the PHP test); empty `allowed_hosts` list → always refuses (PHP behavior: config present but empty).
3. **Config-key-absent semantics**: decide and test the Rust analog of PHP's "missing `allowed_hosts` key skips the check" (a `Option<Vec<String>>` section field can reproduce it exactly — recommend keeping).
4. **Creation off-switch**: `automatically_create_missing_users = false` + unknown email → 500, zero rows, guest.
5. **No-user-class equivalent**: with D2, unregistered model name → the `InvalidUserClass` message; without D2 this error can't occur (compile-time types) — document the difference.
6. **CSRF**: verify the endpoint rejects a forged cross-site POST (test client's same-origin default must be consciously bypassed — mechanics **[Investigate]**).
7. **Mass-assignment honesty**: assert `user_attributes` cannot create rows when the gate refuses, and that `#[serde(skip)]`/`PasswordHash` model hygiene holds for created users (no password serialization leaks).
8. **Session hygiene**: after login the session id must differ from pre-login (fixation defense, §8.1) — assertable via session cookie comparison if the test client exposes cookies (**[Investigate]**).

## 16. Documentation and publishing requirements **[Recommendation]**

- **README.md**: original-structure port (what it does, install, config table, usage, template example, JS/Inertia usage, "how it works", security warning block mirroring "never display login links on publicly reachable hosts"), adapted to Cargo/Jinja.
- **Crate metadata** (mirror `spatie-laravel-package-tools`): `description`, `repository`, `documentation` (docs/ tree), `license = "MIT"`, `keywords = ["laravel", "login", "development"]`, `categories`, `rust-version = "1.99"`, `edition = "2024"`, `include` list (src, tests, build.rs, docs, README, LICENSE, CHANGELOG), `[lints.rust] unsafe_code = "forbid"`, `missing_docs = "warn"`.
- **Attribution**: MIT license preserved with spatie copyright notice retained + port author line; README credits the original.
- **docs/ tree** (`_index.md`, `installation-and-setup.md`, `usage.md`, `testing.md`, `changelog.md`) matching the Spatie port convention so the docs site can index it.
- **CI** (`.github/workflows/ci.yml`): `cargo build`, `cargo test` (with sqlite/minijinja dev features), `cargo clippy -- -D warnings`, `cargo fmt --check`, MSRV job; optional `cargo publish --dry-run` job.
- **crates.io checklist**: name availability check for the chosen crate name (D1) — `laravel-login-link` appeared unclaimed in the crates.io search performed for this report, re-verify at publish time; `cargo publish --dry-run`; docs build (`docs.rs` builds with `all-features` metadata decision).
- **Versioning**: start `0.1.0`; CHANGELOG from day one (spatie convention).
- **Directory submission**: the "Laravel Package Port directory" — this report found crates.io ecosystem listings (`laravel-*` ports) and Spatie's port index; no separate submission form was found. **[Investigate]** the exact venue the user means before publishing (question Q7).

## 17. Implementation roadmap **[Recommendation]** — small, verifiable phases

| Phase | Task | Verification gate |
| --- | --- | --- |
| 0 | Decisions D1–D5 (§18/§13) approved | your sign-off |
| 1 | Crate scaffold: Cargo.toml (laravel-rust database feature), rust-toolchain, lib.rs, CI; test harness `configure()`/`create()` with migrations + factories + auth wiring | `cargo test` runs an empty test through a booted app with `Auth<User>` resolving; **closes [Investigate] items on test harness, host-header control, CSRF-in-tests, error-render semantics** |
| 2 | Config section + provider registration (config defaults, env vars, app override) | test: defaults visible; app `section_mut` override wins |
| 3 | Route + input: `route.post("/laravel-login-link-login", …)`, `LoginLinkInput` parse, echo-handler returning a redirect to `/` | test: POST parses all six fields (form and JSON bodies) |
| 4 | Environment gate + `NotAllowedInCurrentEnvironment` | tests: allowed env passes, others 500 + guest |
| 5 | Host gate + glob matcher (+ absent-key semantics) | tests incl. `*.test` pattern, empty list |
| 6 | Typed user resolution + login: first-user / email / key identifiers via `M::META` + typed/`col()` conditions; `Auth::login` | tests: create-and-login, existing-user login, no-duplicate-creation, `assert_authenticated_as` |
| 7 | Errors + auto-create off-switch | tests: `DidNotFindUserToLogIn` path; messages match PHP |
| 8 | Auto-create via factory defaults | tests: user created with factory defaults + identifier/attributes applied |
| 9 | Dynamic `user_attributes` (**§18-R2 spike first**: pick Assignments vs raw-insert path) | tests: role-attribute find/create, email+attributes merge order |
| 10 | Redirect chain: `redirect_url` → config target → intended → `/` | tests mirroring F13/F14/F15 |
| 11 | Guard/user_model registry (D2) or documented typed-only behavior | tests: guard test port; error on unknown names |
| 12 | Macro view component + namespace + env gate + `csrf_field` | component tests (10 ports) |
| 13 | README/docs/LICENSE/CHANGELOG, crates.io dry run, GitHub repo polish | `cargo publish --dry-run` green; docs reviewed by you |

Phases 4–10 depend on 1–3; the F7 spike (phase 9) is the only genuinely uncertain build item and is deliberately isolated late, after everything else works.

## 18. Risks and unresolved questions

**R1 — Runtime guard/model selection (F10/F12).** Typed guards + no package guard registration (§8.8). Mitigated by the D2 registry; without it, behavior differs from PHP for multi-guard apps. *Biggest fidelity gap.*

**R2 — Dynamic attribute creation (F7/F8).** The runtime write path (`Assignments::__set` doc-hidden; `db::table().insert_returning_as::<M>()` raw, bypassing factory defaults/timestamps/password hashing unless replicated). Spike in phase 9 will pick: (a) hidden-API use (fragile across framework versions), (b) raw insert + manual timestamp/password handling + model re-hydration, or (c) `first_or_create` for typed identifiers + `update_values` for dynamic extras. Each has fidelity tradeoffs on created-row completeness.

**R3 — `redirect_route_name`** (F14): config would hold a path/URL instead of a route name (D3). Small semantic shift, documented.

**R4 — Intended-URL key**: `url.intended` const is `pub(crate)`; string-literal use works today but could break on a framework rename. Alternative `Redirect::intended(fallback_handler, …)` needs an app-provided handler. Spike in phase 10.

**R5 — Component env gate data path**: whether package templates can read config/shared data at render time, or the gate travels as a macro argument / README-instructed template condition. Spike in phase 12.

**R6 — Test-client capabilities**: Host-header control, cookie/session-id visibility, and CSRF-negative requests in the test client — unverified; phase 1 spike settles all three, and test designs in §14/§15 adapt accordingly.

**R7 — Error → response semantics**: assumed `Err` ⇒ 500 like PHP's uncaught exceptions (§8.9 [Investigate]); if the framework renders differently (e.g. 400 default), the port maps its errors explicitly.

**R8 — `#[doc(hidden)]` API dependence** (if R2 picks option (a)): hidden APIs can change in any 0.x release — argues for the version cap in D5.

**Q1 (D1)** — crate name: `laravel-login-link` (matches your repo + `laravel-*` ecosystem convention) or `spatie-laravel-login-link` (Spatie port convention). Recommend the former.
**Q2 (D2)** — ship the app-filled model/guard registry to preserve request-level `guard`/`user_model`? Recommend yes.
**Q3 (D3)** — accept `redirect_route_name` → `redirect_target` (path/URL) rename? Recommend yes, documented in README.
**Q4 (D4)** — require the framework `database` feature rather than feature-gating the whole package? Recommend yes.
**Q5 (D5)** — dependency cap: `>=0.7.0, <0.8.0`. Recommend yes.
**Q6** — the four exception *messages* are reproduced verbatim (they name config guidance in PHP terms); acceptable, or reword for Rust? Recommend verbatim for port recognizability.
**Q7** — which venue is the "Laravel Package Port directory" (crates.io listing, a Spatie-style index, or another site)? Affects §16 submission steps.

**Explicit non-goals (per your instruction):** no API-token generation, no rate limiting, no signed links, no features absent from the PHP package.
