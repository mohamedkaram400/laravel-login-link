# Implementation Plan: laravel-login-link (Rust port)

**Status:** Planning only — no implementation performed.
**Companion document:** [PORTING_RESEARCH.md](PORTING_RESEARCH.md) (evidence base; `[PHP-verified]` / `[Rust-verified]` labels carry over).
**Framework:** `laravel-rust` 0.7.0. **Workflow:** phase-by-phase; no phase starts before the previous phase's verification gate passes and you approve the report.

---

## 1. Project scope and goals

1. Faithfully port spatie/laravel-login-link v1.6.x to Laravel for Rust: same endpoint, same config surface, same guards/redirect semantics, same security gates, same error messages.
2. Publish as `0.1.0` on crates.io; submit to the Laravel Package Port directory.
3. Every original feature (F1–F20 in the research report §4) is either implemented, adapted with a documented mechanism change, or explicitly documented as N/A. Nothing is silently dropped.
4. Explicit non-goals: API-token generation, rate limiting, signed links, any feature absent from the PHP package.
5. **v0.1.0 direction (Phase 0 decision):** simple, reliable, maintainable. Preserve the important original functionality, but do not introduce complex abstractions to reproduce features the framework does not support naturally — such gaps become documented limitations instead.

**Existing repository work preserved:** `.gitignore` (cargo standard + cargo-mutants section — kept as-is), `docs/PORTING_RESEARCH.md` (kept, corrected), the current placeholder `Cargo.toml`/`src/main.rs` ("Hello, world!") are **intentionally replaced** in Phase 1 — converting the crate from a binary to a library, which requires removing `src/main.rs`. No other files exist to preserve.

## 2. Original PHP feature → Rust implementation mapping

| Feature (research §4) | Rust implementation | Phase |
| --- | --- | --- |
| F1 POST `/laravel-login-link-login` (web group) | `app.routing().web(\|route\| route.post(...))` in the provider's `register` — verified pattern (`foundation/provider.rs:57-60`) | P4 |
| F2 Environment allowlist | `laravel::config().app.env.as_str()` membership check | P5 |
| F3 Host allowlist + fnmatch patterns | `request.host()` + glob matcher (`*`/`?`); absent-key skip semantics via `Option<Vec<String>>` | P6 |
| F4 Login first user | query with no conditions → `.first()` → `auth.login(&user)` | P7 |
| F5 Login by email | typed column / `col("email")` condition | P7 |
| F6 Login by primary key | `M::META.key` + parsed key condition | P7 |
| F7 Arbitrary `user_attributes` | name-validated `col()` conditions; creation per phase-9 PoC outcome | P9 |
| F8 Auto-create missing user | factory defaults + resolved attributes | P8 |
| F9 Auto-create off switch | config bool → `DidNotFindUserToLogIn` | P8 |
| F10 `guard` request field | **accepted and ignored** — the endpoint's guard is fixed by the provider's type parameter (D2=b); documented limitation | P4 (input), P12 (component field), P11 (behavior tests + docs) |
| F11 `user_model` config key | compile-time analog: the model is the provider's type parameter | P7 (+P11 for multi-model tests) |
| F12 `user_model` request field | **accepted and ignored** — multi-model is expressed by wiring additional endpoints, one per model (D2=b); documented limitation | P11 |
| F13 `redirect_url` request field | `Redirect::to(url)` | P4 (minimal) + P10 (final precedence) |
| F14 `redirect_route_name` | config `redirect_target: Option<String>` path/URL (D3) | P10 |
| F15 Redirect to intended URL | `session.pull("url.intended")` → fallback `Redirect::to("/")` | P10 |
| F16 Blade component | Jinja macro component in package view namespace | P12 |
| F17 Vue/React Inertia components | **N/A** — endpoint stays plain-POST callable; documented in README | P13 |
| F18 `login_link_controller` override | `register_route: bool` config + `pub` generic controller the app can route itself | P4 |
| F19 `middleware` config key | **documented limitation** — web group is fixed at registration (framework design) | P4 note, P13 docs |
| F20 Publishable config/views | typed section override + `resources/views/vendor/<ns>/` override convention | P3, P12, P13 |

## 3. Final proposed crate architecture

```
laravel-login-link/
├── Cargo.toml                  # lib crate; laravel-rust >=0.7.0,<0.8.0, default-features=false, features=["database"]
├── rust-toolchain.toml         # stable; rust-version = "1.99" declared in Cargo.toml
├── build.rs                    # (added in P12) rerun-if-changed for resources/views
├── src/
│   ├── lib.rs                  # module wiring; pub use provider/config/errors/controller
│   ├── config.rs               # #[derive(Section, Clone)] LoginLinkConfig — P3
│   ├── provider.rs             # LoginLinkServiceProvider<M> impl ServiceProvider — P3/P4
│   ├── input.rs                # #[laravel::input] LoginLinkInput — P4
│   ├── controller.rs           # pub async fn login<M>(auth: Auth<M>, request: Request, session: Session) — P5+ grown
│   ├── users.rs                # identifier/attribute resolution + find-or-create — P7-P9
│   └── errors.rs               # three runtime-reachable error types + one documented-unreachable, PHP-verbatim messages — grown P5/P6/P8
├── resources/views/login-link.html   # macro component — P12
├── tests/
│   ├── common/mod.rs           # configure()/create() factory, test models User/Admin/Customer + factories + migrations — P2
│   ├── probe.rs                # framework probes — P2 (kept as living documentation)
│   ├── config.rs               # P3
│   ├── input.rs                # P4
│   ├── gates.rs                # P5/P6
│   ├── controller.rs           # P7-P11 (ports LoginLinkControllerTest's 20 cases)
│   ├── component.rs            # P12 (ports LoginLinkComponentTest's 10 cases)
│   └── provider.rs             # P12 (route + view-override checks)
├── docs/
│   ├── PORTING_RESEARCH.md     # research evidence base (exists)
│   ├── IMPLEMENTATION_PLAN.md  # this document (exists)
│   ├── EXECUTION_LOG.md        # mandatory per-phase execution log (created in P0)
│   └── (site docs: _index.md, installation-and-setup.md, usage.md, testing.md, changelog.md) — P13
├── README.md, CHANGELOG.md, LICENSE.md — P13
└── .github/workflows/ci.yml — P1 (build/test/clippy/fmt), extended P14
```

**Controller spine (verified APIs):** `Auth<U>: FromRequestParts` (`laravel-rust-http src/auth/guard.rs:409`) → handlers take `auth: Auth<M>`; `Request` last (`docs/requests.md:40-45`); `Session` extractor public; `auth.login(&user).await?` regenerates the session id; provider hooks per `foundation/provider.rs:69-152`; `providers.add(LoginLinkServiceProvider::<User>)` (generic unit struct; TypeId dedup — distinct models are distinct provider types).

## 4. Phase 0 decision record (approved)

All decisions were approved by the project owner on completing Phase 0. They are binding for all phases and recorded permanently in [EXECUTION_LOG.md](EXECUTION_LOG.md).

| # | Decision | Approved outcome |
| --- | --- | --- |
| D1 | Crate name | **`laravel-login-link`** |
| D2 | Guard/user-model resolution | **Option (b): typed-only authentication — one configured user model per endpoint.** The dynamic registry is **not** implemented in v0.1.0. The endpoint always authenticates against the model its provider was typed with; request-level `guard` and `user_model` fields are accepted (and rendered by the component for surface parity) but do not switch models/guards. Documented as a limitation; registry support may be considered in a future version. |
| D3 | `redirect_route_name` rename | **Approved** → config field `redirect_target: Option<String>` (path/URL) |
| D4 | Feature gating | **Approved** → framework `database` feature is a required dependency |
| D5 | Framework version cap | **Approved** → `laravel-rust >=0.7.0, <0.8.0` |
| D6 | Host glob matcher | **Approved** → hand-written `*`/`?` matcher, no additional dependency |
| D7 | Absent `allowed_hosts` semantics | **Approved** → `Option<Vec<String>>` (`None` = check skipped, PHP parity) |
| D8 | Error messages | **Approved** → original PHP messages preserved verbatim |
| Q7 | Package Port directory venue | **Deferred to Phase 13** |

**Consequences of D2 = (b), applied across the plan:**

- The single endpoint always resolves `M` from its provider's type parameter — the compile-time analog of PHP's `user_model`/auth-provider resolution (F11).
- `guard` and `user_model` request fields are parsed (and rendered as hidden inputs by the component) but **ignored at runtime**; this is the documented deviation. PHP's "invalid `user_model` silently ignored" precedent makes ignoring the closest-faithful typed behavior.
- `InvalidUserClass` is structurally unreachable in a typed port (the model cannot fail to resolve at runtime). It is **not implemented as dead code**; its PHP message and rationale are documented where errors live (P5) and in the README deviations list (P13).
- The two PHP custom-model controller tests port as multi-model tests: a second test route wired to the public controller typed on `Customer` proves the generic controller works for any model — that is the D2(b) way to serve several models (one endpoint per model).
- No registry module exists; `src/registry.rs` is removed from the architecture.

## 5. Implementation phases

**Conventions for every phase:** targeted tests only (`cargo test --test <file> <filter>`); one full `cargo test` at Phase 14. Any `[Investigate]` finding that contradicts an assumption **stops the phase** and is reported before code adapts. **Mandatory:** before presenting a phase's completion report, append its entry to [EXECUTION_LOG.md](EXECUTION_LOG.md) following that file's entry format — exact commands run, real test results, blockers, deviations; never log a command or result that did not happen, and record blockers instead of moving past them.

### Phase 0 — Decision gate ✅ COMPLETED

- **Objective:** freeze D1–D8 + Q7 so no phase builds on a rejected design.
- **Functionality:** none (documentation only: this plan updated, [EXECUTION_LOG.md](EXECUTION_LOG.md) created).
- **Outcome:** all decisions approved (see §4); D2 resolved to typed-only (b); Q7 deferred to P13. Gate **G0: PASSED**.
- **Dependencies:** none.

### Phase 1 — Crate scaffold and toolchain

- **Objective:** a building, linting library crate with CI, ready to receive code.
- **Functionality:** convert bin → lib; declare framework dep; wire CI; declare MSRV/lints/metadata; verify `cargo` toolchain ≥ 1.99.
- **Files created/modified:** `Cargo.toml` (rewrite: `[lib] name = "laravel_login_link"`, `edition = "2024"`, `rust-version = "1.99"`, deps: `laravel-rust = { version = ">=0.7.0, <0.8.0", default-features = false, features = ["database"] }`; dev-deps: `laravel-rust` with `database-sqlite`, `minijinja`; `tokio` (macros, rt-multi-thread) — kept only if P2 proves `#[laravel::test]` needs it; lints `unsafe_code = "forbid"`, `missing_docs = "warn"`); **delete `src/main.rs`**; create `src/lib.rs` (empty lib with crate docs); `rust-toolchain.toml`; `.github/workflows/ci.yml`; `.gitignore` untouched. `Cargo.lock` will regenerate (committed from Phase 14 on).
- **Dependencies:** Phase 0 (D4, D5, D1 provisional).
- **Technical questions:** does the installed toolchain satisfy `rust-version = "1.99"`? Does `laravel-rust 0.7.0` resolve cleanly with `default-features = false` + `database`?
- **Tests:** one compile-only smoke test (`tests/scaffold.rs`: `#[test] fn crate_compiles() {}`).
- **Commands:** `cargo build`; `cargo test --test scaffold`; `cargo clippy -- -D warnings`; `cargo fmt --check`; `rustc --version`.
- **Completion criteria:** all four commands green; no `main.rs`; CI workflow file valid YAML (locally reviewed).
- **Report:** toolchain version, dep tree size (`cargo tree -e no-dev | wc -l`), any feature-unification surprises; `EXECUTION_LOG.md` entry appended per the phase conventions.

### Phase 2 — Test harness and framework probes (proof-of-concept spike)

- **Objective:** boot a real test app exercising auth, sessions, routing, and probing every `[Investigate]` item that later phases depend on. This phase carries the plan's highest uncertainty and must be reported in detail.
- **Functionality:** test fixture app with a `#[model]`+`#[derive(Authenticatable)]` `User` (id/name/email/password/timestamps), `#[factory]` UserFactory, an embedded migration creating `users`, `with_auth(auth.session::<model::Users<User>>())`, host routes; probes:
  1. **Generic route registration** — can `route.post(path, handler)` accept a generic fn instantiated per model, or is a closure shim required?
  2. **Extractor order** — `Auth<M>` + `Session` + `Request` parameter ordering compiles and resolves.
  3. **Full-stack POST** — form and JSON bodies through the web group; session cookie issued.
  4. **CSRF negative** — can a test request be made to fail `PreventRequestForgery` (e.g. hostile `Origin`)? Record the mechanism or record "not reproducible in tests".
  5. **Host control** — override the Host seen by `request.host()` (header? `.from`? APP_URL?).
  6. **Error semantics** — what status/body does a handler `Err` produce on a web POST (R7).
  7. **Env override** — `#[laravel::test(app = ...)]` + `.with_env("APP_ENV", "production")` yields `config().app.env == Other/Production`.
  8. **`session.pull("url.intended")`** reachable from a handler; `Authenticate` middleware sets it when a guest hits an `Authenticate`-protected route.
  9. **tokio dev-dep necessity** — do tests run without explicit tokio?
- **Files created:** `tests/common/mod.rs` (configure()/create() + models/factories/migrations); `tests/probe.rs` (each probe one `#[laravel::test]`, clearly named, with `//!` doc comments recording findings); possibly `Cargo.toml` delta (tokio).
- **Dependencies:** Phase 1.
- **Technical questions:** the nine probes above — these are the phase.
- **Tests:** all probes green (or explicitly documented as "mechanism X unavailable, fallback Y chosen").
- **Commands:** `cargo test --test probe`.
- **Completion criteria:** every probe answered in writing inside `tests/probe.rs` doc comments; no probe silently skipped.
- **Report:** a findings table (probe → result → consequence for P4–P12). **You approve the fallout (especially the generic-handler and CSRF findings) before P3.**

### Phase 3 — Configuration section

- **Objective:** `LoginLinkConfig` with PHP-file parity, env-var support, app override.
- **Functionality:** `#[derive(Section, Clone)]` struct: `allowed_environments: Vec<String>` (default `["local"]`), `allowed_hosts: Option<Vec<String>>` (default `Some(vec!["localhost","127.0.0.1","*.test"])` — PHP default; `None` = check skipped, D7), `automatically_create_missing_users: bool` (default true), `redirect_target: Option<String>` (D3), `register_route: bool` (default true, F18) — each `#[env("LOGIN_LINK_…")]`; provider sets defaults via `config.set` in its `config` hook.
- **Files created/modified:** `src/config.rs`; `src/provider.rs` (skeleton with `config` hook only); `tests/config.rs`.
- **Dependencies:** Phase 2 (D7 shape).
- **Technical questions:** `#[env]` separator syntax for `Vec<String>` (verify in `laravel::config` docs/source during the phase); does `Section` require `Default`?
- **Tests:** defaults present in a fresh app; `with_config section_mut` override wins (framework precedence, verified in `foundation/provider.rs:595-615`); `#[env]` var overrides default; `None` vs empty vs absent semantics for `allowed_hosts`.
- **Commands:** `cargo test --test config`.
- **Completion criteria:** all config tests green; config fields match PHP keys 1:1 modulo D3/D7.
- **Report:** final config field list + any env-var syntax discovered.

### Phase 4 — Route registration and input parsing

- **Objective:** the endpoint exists in the web group and parses the six request fields exactly as PHP's `LoginLinkRequest` would.
- **Functionality:** provider `register`: if `register_route`, `app.routing().web(|route| route.post("/laravel-login-link-login", …))` (dispatch form per P2 probe 1); `#[laravel::input] LoginLinkInput { email: Option<String>, key: Option<String>, redirect_url: Option<String>, guard: Option<String>, user_model: Option<String>, user_attributes: Option<UserAttributes> }` where `UserAttributes` accepts both a JSON-encoded **string** and a native object (research §10 quirk fix); per D2=b, `guard` and `user_model` are parsed and carried but **not acted on at runtime** (documented in code docs); handler body at this stage: parse → honor `redirect_url` (`Redirect::to`) else `Redirect::to("/")`; F19 note documented in code (`//!` comment) and deferred to docs.
- **Files created/modified:** `src/input.rs`; `src/controller.rs` (echo-stage handler); `src/provider.rs` (route registration); `src/lib.rs` (exports); `tests/input.rs`; `Cargo.toml` delta: `serde`, `serde_json`.
- **Dependencies:** Phase 3; P2 probes 1–3.
- **Technical questions:** does `#[laravel::input]` support an untagged-ish "string or object" enum for `user_attributes` (serde `untagged` enum)? Do TrimStrings/ConvertEmptyStringsToNull apply to JSON bodies the way PHP's input trimming does (affects empty-string email)?
- **Tests:** form POST with every field → parse observed via redirect; JSON POST with all fields; `user_attributes` as JSON string; `user_attributes` as object; empty-body POST; `register_route=false` → route absent (404); app-registered custom handler via the public controller fn (F18 shape).
- **Commands:** `cargo test --test input`.
- **Completion criteria:** all input tests green; endpoint reachable only in web group; parse never rejects well-formed requests (no 422s).
- **Report:** parse behaviors observed (empty strings, coercion) vs PHP expectations.

### Phase 5 — Environment gate

- **Objective:** reproduce `ensureAllowedEnvironment` + `NotAllowedInCurrentEnvironment` exactly.
- **Functionality:** `ensure_allowed_environment()` — current env (from `laravel::config().app.env.as_str()`) must be in `allowed_environments`, else `Err(NotAllowedInCurrentEnvironment)` with the verbatim PHP message (D8) listing the allowed envs joined PHP-style (`` `a`, `b` and `c` ``); checked before host gate; errors map to 500 per P2 probe 6 findings (explicit mapping if the framework defaults differently).
- **Files created/modified:** `src/errors.rs` (error type + PHP-verbatim `make()` constructors; module doc notes that PHP's fourth error `InvalidUserClass` is structurally unreachable in the typed port per D2=b); `src/controller.rs` (first step wired); `tests/gates.rs`.
- **Dependencies:** Phase 4.
- **Technical questions:** error → HTTP 500 mapping mechanism (P2 probe 6 outcome; `laravel::abort` vs `Err` return).
- **Tests:** POST in `testing` when `allowed_environments=["testing"]` (test factory default) proceeds; `production` app → 500 + `assert_guest`; arbitrary `Other("other-environment")` → 500 (ports the PHP test); message content asserted via body/`assert_see` if the framework surfaces it.
- **Commands:** `cargo test --test gates environment`.
- **Completion criteria:** gate order (env before host before anything else) provable by test; no user resolution occurs on refusal (zero rows).
- **Report:** error-rendering behavior observed.

### Phase 6 — Host gate

- **Objective:** reproduce `ensureAllowedHost` incl. fnmatch patterns and absent-key skip.
- **Functionality:** `ensure_allowed_host(&request)` — `request.host()` matched against `allowed_hosts`; `None` (key absent) skips entirely; `Some([])` refuses everything; pattern matching `*`/`?` via D6 choice (hand-rolled matcher in `src/host_match.rs` if D6 = roll-our-own, else `wildmatch` dep added); `NotAllowedInCurrentHost` with verbatim message (D8).
- **Files created/modified:** `src/errors.rs`; `src/controller.rs`; `src/host_match.rs` (D6) or `Cargo.toml` (+`wildmatch`); `tests/gates.rs`.
- **Dependencies:** Phase 5; P2 probe 5 (host control in tests); D6, D7 decided.
- **Technical questions:** how is `request.host()` populated in the test client (probe 5 outcome)? Any interaction with global `TrustHosts` middleware (does it reject `testing-host`-style hosts before the gate? — must verify, fallback: document the interplay).
- **Tests:** disallowed host → 500 + guest (PHP test port); `*host` pattern passes (`testing-host`); `*.test` default matches; `Some([])` refuses; `None` skips (host check bypassed with a non-matching host); env-gate ordering test (wrong env + wrong host ⇒ environment error wins).
- **Commands:** `cargo test --test gates host`.
- **Completion criteria:** pattern behavior identical to PHP's `fnmatch` for `*`/`?` cases in tests; both gates ordering proven.
- **Report:** matcher choice + `TrustHosts` interplay finding.

### Phase 7 — User resolution and session login (existing users)

- **Objective:** identifiers (none/email/key) find an existing user and log them in.
- **Functionality:** `src/users.rs`: build conditions — none → no filter; `key` → `col(M::META.key.name()).eq(parsed_key)` (parse failures ⇒ treated as no match; documented); `email` → `col("email").eq(email)`; precedence key > email (PHP); query `M::query().filter(...).first()`; on hit `auth.login(&user).await?`; resolution of `M` comes from the provider type parameter (F11 compile-time analog). `Auth<M>` bounds per §3 spine.
- **Files created/modified:** `src/users.rs`; `src/controller.rs`; `tests/controller.rs` (first block).
- **Dependencies:** Phases 4–6; P2 probe 1/2 (generic handler + extractors).
- **Technical questions:** generic query path — typed `M::email` column access inside generic code requires runtime `col()` (as `model::Users` does, `src/model/users.rs:195-203`); verify `col().eq()` accepts the key's parsed type for `i64` keys; email column missing on the model → compile-time? runtime? (must degrade like PHP would with a helpful error).
- **Tests** (users pre-seeded by factories): first-user login (`assert_authenticated_as(&first)`); no duplicate creation; login by email (existing); login by key (existing); key precedence over email when both sent (PHP behavior: `key` checked first — verify PHP: yes, `getAuthenticatableIdentifier` returns key first).
- **Commands:** `cargo test --test controller resolve`.
- **Completion criteria:** PHP's `it can login an existing…` test family ports green; login persists across a second request (session stickiness check via follow-up authenticated GET).
- **Report:** generic-query mechanics used; any bound changes to `M`.

### Phase 8 — Automatic user creation and the off switch

- **Objective:** factory-based creation of missing users + `DidNotFindUserToLogIn`.
- **Functionality:** when `first()` misses: if `automatically_create_missing_users` false → `Err(DidNotFindUserToLogIn)` (verbatim message, D8); true → create via the **typed** path available to a package (factory defaults + typed identifier attributes — email/key applied; arbitrary attributes deferred to P9). Creation mechanism chosen here must be the one P9 builds on.
- **Files created/modified:** `src/users.rs`; `src/errors.rs`; `src/controller.rs`; `tests/controller.rs`.
- **Dependencies:** Phase 7.
- **Technical questions:** **how does a package create a user through the app's factory?** The app's `#[factory]` generates `M::factory()` — usable from generic code? (probe; fallback: `first_or_create` with typed identifier + framework defaults, or a documented `NewUser` hook trait the app implements). Password/timestamp handling on the chosen path.
- **Tests:** create-and-login first user (PHP `it will create and login a user`); second POST doesn't duplicate; create by email; create by key; off-switch → 500, zero rows, guest (PHP `it can will not create a user…`).
- **Commands:** `cargo test --test controller create`.
- **Completion criteria:** creation honors factory defaults (assert name/password/role present); identifier + factory defaults both applied; off-switch exact.
- **Report:** creation mechanism decision + factory-from-package outcome.

### Phase 9 — Dynamic `user_attributes` (PoC then integration)

- **Objective:** arbitrary attribute filters and creation overrides (F7) — the plan's riskiest build item, isolated here.
- **Functionality:** **PoC step (one test, one spike commit):** pick the write/read path for runtime name→value pairs on a generic `M`: (a) name-validate against `M::META.columns` + `col(name).eq(value)` filters (reading is proven), creation via (b1) `Assignments<M>::__set` (doc-hidden), (b2) `db::table(M::META.table)` raw insert + hydration + manual timestamps/password, or (b3) typed identifier create + `update_values(values!{ … })` for dynamic extras. Then integrate: merge order = identifier **first**, `user_attributes` override (PHP `array_merge([identifier], attributes)`); unknown column names → PHP-equivalent behavior (SQL error ⇒ 500) or explicit clean error — decided by PoC and documented.
- **Files created/modified:** `src/users.rs`; `tests/controller.rs`; possibly `Cargo.toml` (nothing new expected).
- **Dependencies:** Phase 8.
- **Technical questions:** the PoC matrix above — especially timestamps/password hashing and model re-hydration on (b2); serde_json::Value → column value conversion for common types (String/ints/bool) on each candidate.
- **Tests:** create + login with `role` attribute (PHP port); find existing by attributes; email + attributes merged (PHP `can create a user with both email…`); attributes survive on the created row (assert via re-query); `user_attributes` object-shaped payload (Inertia quirk path).
- **Commands:** `cargo test --test controller attributes`; spike first as `cargo test --test probe attributes_poc`.
- **Completion criteria:** PoC decision recorded in code docs with tradeoffs; all attribute tests green; no hidden-API use left undocumented.
- **Report:** chosen path + explicit list of any `#[doc(hidden)]` APIs used (feeds D5/R8). **Gate: you approve the chosen write path before P10.**

### Phase 10 — Redirect chain

- **Objective:** full `getRedirectUrl` precedence and intended-URL fallback.
- **Functionality:** `redirect_url` (request) → `redirect_target` config (D3) → intended → `/`; intended via `session.pull::<String>("url.intended")` (P2 probe 8 mechanics; R4 fragility documented in code); final fallback `Redirect::to("/")` (PHP `intended()` default).
- **Files created/modified:** `src/controller.rs`; `tests/controller.rs`.
- **Dependencies:** Phase 4 (redirect_url), Phase 3 (config target); probe 8.
- **Technical questions:** setting up an intended URL in a test (hit an `Authenticate`-protected page as guest first, then POST the endpoint — mirrors the real flow); does `pull` return `None` when the key holds a non-String?
- **Tests:** explicit `redirect_url` wins (PHP `can redirect to a specific url`); config target used when no request URL (PHP `will redirect to the configured route name by default` — adapted per D3); intended URL consumed when set (and cleared after — framework `pull` semantics); bare POST redirects to `/`.
- **Commands:** `cargo test --test controller redirect`.
- **Completion criteria:** precedence order proven by three overlapping tests; intended URL consumed exactly once.
- **Report:** R4 status (string-literal key risk) + chosen fallback mechanics.

### Phase 11 — Typed-only multi-model behavior (D2=b): verification and documentation

- **Objective:** prove and document the typed-only model resolution — one configured user model per endpoint; no registry code (D2=b).
- **Functionality:** behavior locks for the accepted deviation: the endpoint always uses its provider's `M`; `guard`/`user_model` request fields are accepted and ignored (component still renders them for markup parity); several models are served by wiring additional endpoints (app-registered routes to the `pub` generic controller typed on each model). Documentation of the limitation lives in code docs now and the README deviations list in P13; registry support noted as a future-version possibility. **No `src/registry.rs`; no registry macro; no new dependencies.**
- **Files created/modified:** `src/controller.rs` / `src/lib.rs` (doc comments only); `tests/controller.rs`; `tests/common/mod.rs` (Customer model + factory; second test route to `login::<Customer>`).
- **Dependencies:** Phases 7–10.
- **Technical questions:** can a second route to the same generic controller with a different `M` coexist in the fixture app (route/handler typing per P2 probe 1)? Does `Auth<Customer>` resolve against a separately registered `Customer` guard in the same app?
- **Tests:** PHP `it will create and login a user on a specific guard` ported as: the Admin case becomes an `Admin`-typed endpoint test (fixture second route) proving model separation; PHP custom-model tests (`can login an existing custom model…`, `can create and login a custom model…`) ported against the `Customer`-typed route; `guard`/`user_model` sent on the default endpoint are ignored — login lands on the endpoint's own model (D2=b parity tests, documenting the deviation).
- **Commands:** `cargo test --test controller models`.
- **Completion criteria:** generic controller proven against a second model via a second endpoint; ignored-field behavior locked by tests; limitation documented in code docs.
- **Report:** multi-model test outcomes + exact wording of the limitation doc (feeds P13).

### Phase 12 — View component

- **Objective:** the Jinja macro component reproducing `<x-login-link>` markup and behavior (F16).
- **Functionality:** `resources/views/login-link.html` — `{% macro login_link(email=none, key=none, user_attributes=none, label="Developer Login", redirect_url=none, guard=none, user_model=none, attrs={}) %}` rendering: form `method="POST"` action `/laravel-login-link-login`, `csrf_field()`, six hidden inputs (email/key/redirect_url/guard/`user_attributes` JSON-encoded/`user_model`), button with `attributes(attrs)` class override defaulting `underline` (exact PHP logic: caller class **replaces** `underline` — implement via `has/get`, not `merge`), env gate (mechanism per R5 spike: kwarg `enabled=true` + registered shared data, or template-level config access — whichever the spike proves); provider registers `views().namespace("laravel_login_link", laravel::embed!("resources/views"))`; `build.rs` added.
- **Files created/modified:** `resources/views/login-link.html`; `build.rs` (new); `src/provider.rs` (views registration); `src/lib.rs`; `tests/component.rs`; `tests/provider.rs`.
- **Dependencies:** Phases 2–4; P2 findings on views; R5 spike first (one probe test: can the template see `allowed_environments` via shared data/config?).
- **Technical questions:** R5 (env-gate data path); `csrf_field()` availability inside a package-namespace view; route() helper vs literal action URI (plan: literal URI — stable contract, §10-1).
- **Tests:** ports of the 10 component tests as structural assertions: bare render (all hidden inputs present, empty values, `user_attributes="[]"`, default label `Developer Login`, class `underline`); custom email/key/label/guard/user_model/redirect-url; class replacement; `user_attributes` JSON round-trip through the rendered `value` attribute; env-gate renders nothing in disallowed env; vendor-override path (`resources/views/vendor/laravel_login_link/login-link.html`) replaces the template (F20).
- **Commands:** `cargo test --test component`; `cargo test --test provider`.
- **Completion criteria:** snapshot-equivalent structural parity with the PHP HTML snapshots (research §4/F16 references); override mechanism proven.
- **Report:** R5 outcome and final template gate design.

### Phase 13 — Documentation, packaging, and publishing preparation

- **Objective:** ship-ready docs and crate metadata; no behavior changes.
- **Functionality:** README (structure mirroring the PHP README, incl. the security warning and the plain-JS/Inertia POST section covering F17); `LICENSE.md` (MIT, spatie copyright retained + port attribution); `CHANGELOG.md` (0.1.0); `docs/` site tree; crate metadata polish (`description`, `keywords`, `categories`, `include` list, `documentation` link — D1 finalized here); known-limitations section (D2 typed-only `guard`/`user_model` + one model per endpoint, `InvalidUserClass` unreachable, F19 middleware key, string routes → URI contract, D3 rename, `[seq]` fnmatch gap); CI extension (MSRV job, `cargo publish --dry-run`).
- **Files created/modified:** `README.md`, `CHANGELOG.md`, `LICENSE.md`, `docs/*`, `Cargo.toml` (metadata only), `.github/workflows/ci.yml`.
- **Dependencies:** all feature phases; Q7 answered; D1/D3 final.
- **Technical questions:** docs.rs build with `default-features = false` (does it render without features? `package.metadata.docs.rs` decision); crates.io name re-verification.
- **Tests:** none new; doc examples `cargo test --doc` if examples added.
- **Commands:** `cargo publish --dry-run`; `cargo doc --no-deps`; `cargo package --list`.
- **Completion criteria:** dry-run green; README reviewed against original section-by-section; every intentional deviation from PHP documented in one list.
- **Report:** deviations list + dry-run output; **you approve the publishing readiness**.

### Phase 14 — Finalization and release

- **Objective:** full-suite green, polished repo, tag-ready.
- **Functionality:** full test suite run (the only full run per the workflow rules); clippy/fmt clean; README docs test; CI green on the final commit; git hygiene (sensible commit history across phases — commits made only when you ask); version/tag per your release process.
- **Files:** whatever the full-suite run surfaces; `.github/workflows/ci.yml` final.
- **Dependencies:** Phases 1–13.
- **Technical questions:** none anticipated.
- **Tests:** `cargo test` (entire suite); `cargo test --doc`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`.
- **Commands:** all of the above + `cargo publish --dry-run` final.
- **Completion criteria:** everything green; research/plan docs updated with final outcomes; release checklist (§8) fully ticked.
- **Report:** full-suite results + release checklist status; you authorize `cargo publish` (never executed without your explicit go).

## 6. Verification gates (summary)

| Gate | After phase | You must see before proceeding |
| --- | --- | --- |
| G0 | P0 | decision record |
| G1 | P1 | toolchain/deps build report |
| G2 | P2 | **probe findings table** (generic handlers, CSRF, host control, error semantics, env override, intended URL, tokio) — the plan's biggest fork |
| G3 | P3–P6 | config + gates test results; `TrustHosts` interplay note |
| G4 | P7–P8 | resolution/creation mechanism + factory-from-package outcome |
| G5 | P9 | **dynamic-write-path decision** (hidden-API policy) |
| G6 | P10–P12 | redirect mechanics (R4), typed-only behavior locked (D2=b), R5 template gate |
| G7 | P13 | deviations list + dry-run |
| G8 | P14 | full suite + release checklist; explicit publish authorization |

## 7. Risks and fallback options

| Risk | Phase | Fallback |
| --- | --- | --- |
| R1 typed guards can't dispatch by string (F10/F12) | P11 | **Resolved by Phase 0 decision D2=(b):** typed-only, one model per endpoint; `guard`/`user_model` accepted-and-ignored; documented limitation in v0.1.0, registry reconsidered in a future version. No fallback work remains. |
| R2 dynamic creation path (F7/F8) | P9 | candidate ladder b3 (typed create + `update_values`) → b2 (raw insert + manual timestamps/password) → b1 (hidden API; last resort, needs D5 pin) |
| R3 redirect_target semantics shift (F14) | P10 | accepted rename (D3); worst case: drop config key, keep request-field + intended |
| R4 `url.intended` string-literal fragility | P10 | own `LOGIN_LINK_INTENDED_KEY` session key set by nothing (dead) — no; real fallback: accept literal + pin D5 + integration test asserting the key name |
| R5 template env-gate data path | P12 | kwarg `enabled` on the macro + README-instructed `{% if %}` gate (the JS components' README approach — precedent in the original) |
| R6 test-client limits (host/cookies/CSRF) | P2 | restructure affected tests to config-level assertions; document untestable negatives in the security notes |
| R7 error→status mapping | P2/P5 | explicit `laravel::abort(500, message)`-style mapping if `Err` isn't a 500 |
| R8 hidden-API dependence | P9 | avoided unless b1 chosen; then `=0.7.0` pin replaces D5 for that path |
| Framework churn in 0.x | all | D5 cap; phases sized so re-verification is cheap; P2 probes re-run on any framework bump |

## 8. Final release checklist

1. [ ] All 20 PHP controller tests have a ported, passing counterpart (mapping noted in `tests/controller.rs` docs).
2. [ ] All 10 component tests ported (structural assertions documented vs PHP snapshots).
3. [ ] Provider test ported (boot without Blade/resolution — the `app()->resolved(BladeCompiler)` analog: package compiles without minijinja feature).
4. [ ] Security negatives green (env, host incl. patterns + empty + absent, off-switch, CSRF-forgery, session fixation).
5. [ ] Every F1–F20 feature implemented, adapted, or documented N/A (§2 table final state).
6. [ ] Deviations-from-PHP list shipped in README (D2 typed-only `guard`/`user_model`, D3 rename, D7 absent-key semantics, F17, F19, `[seq]` patterns, key-parse strictness, Inertia `user_attributes` fix, `InvalidUserClass` unreachable).
7. [ ] `cargo test`, `clippy -D warnings`, `fmt --check`, `cargo test --doc` green on final commit.
8. [ ] `cargo publish --dry-run` green; crate name confirmed free; metadata/`include` verified; `rust-version = "1.99"`.
9. [ ] LICENSE (MIT + spatie attribution), CHANGELOG, README, docs/ tree complete.
10. [ ] You explicitly authorize `cargo publish`; directory submission (Q7 venue) executed.

---

## Summary

- **Phase 0: COMPLETED** — all decisions approved and recorded (§4 and [EXECUTION_LOG.md](EXECUTION_LOG.md)); Q7 deferred to P13.
- **Remaining phases:** 14 implementation phases (P1–P14), each gated (G1–G8) and logged in `docs/EXECUTION_LOG.md`.
- **Next phase to authorize:** Phase 1 — Crate scaffold and toolchain (scope in §5; D1/D4/D5 now locked, so its dependency on Phase 0 is satisfied).
- **Decisions still needed from you:** none until Phase 13 (Q7 venue); per-phase gates G1–G8 each require your approval to proceed.
- **Findings still needing verification:** the nine Phase-2 probes (generic handler registration, extractor order, CSRF negatives, host control, `Err` semantics, env override, intended-URL session access, tokio necessity, plus the R5 template-data spike in P12) — each is a named test in `tests/probe.rs` with written conclusions before any dependent phase proceeds.
