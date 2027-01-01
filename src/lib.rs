//! Quickly log in to your local environment.
//!
//! A Rust port of [`spatie/laravel-login-link`](https://github.com/spatie/laravel-login-link)
//! for [Laravel for Rust](https://laravel.com/rust). The package registers a
//! `POST /laravel-login-link-login` endpoint that logs the developer in as an
//! existing or newly created user — restricted to allowlisted environments and
//! hosts so it can never run on a publicly reachable deployment.
//!
//! Phase 1 of the implementation plan: crate scaffold only. The service
//! provider, configuration section, controller, and view component arrive in
//! later phases (see `docs/IMPLEMENTATION_PLAN.md`).
