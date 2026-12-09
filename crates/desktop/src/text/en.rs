//! English strings (default language, BCP 47 tag `en`).

pub mod common {
    pub fn task_interrupted<E: std::fmt::Display>(e: E) -> String {
        format!("Task interrupted: {e}")
    }
}

pub mod app {
    pub fn title() -> &'static str {
        "Factory"
    }
}

pub mod nav {
    pub fn home() -> &'static str {
        "Home"
    }
    pub fn channels() -> &'static str {
        "Channels"
    }
    pub fn agents() -> &'static str {
        "Agents"
    }
    pub fn model() -> &'static str {
        "Model"
    }
    pub fn keys() -> &'static str {
        "Keys"
    }
}

pub mod login {
    pub fn title() -> &'static str {
        "Sign in to Factory"
    }
    pub fn subtitle() -> &'static str {
        "We email you a code, no password."
    }
    pub fn continue_button() -> &'static str {
        "Continue"
    }
    pub fn back() -> &'static str {
        "Back"
    }
    pub fn check_email_title() -> &'static str {
        "Check your email"
    }
    pub fn code_sent_to(email: &str) -> String {
        format!("Code sent to {email}")
    }
    pub fn resend_in(secs: u32) -> String {
        format!("Didn't get it? Resend in 0:{secs:02}")
    }
    pub fn resend_now() -> &'static str {
        "Didn't get it? Resend"
    }
    pub fn choose_username_title() -> &'static str {
        "Choose a username"
    }
    pub fn choose_username_subtitle() -> &'static str {
        "This is the name your agents will use."
    }
    pub fn create_account() -> &'static str {
        "Create my account"
    }
    pub fn username_label() -> &'static str {
        "Username"
    }
    pub fn username_placeholder() -> &'static str {
        "e.g. romain"
    }
    pub fn username_available() -> &'static str {
        "available"
    }
    pub fn username_taken() -> &'static str {
        "already taken"
    }
    pub fn username_invalid() -> &'static str {
        "3-30 chars: lowercase letters, digits, _ or -"
    }
    pub fn email_placeholder() -> &'static str {
        "you@example.com"
    }
    pub fn enter_email() -> &'static str {
        "Enter your email."
    }
    pub fn sending_code() -> &'static str {
        "Sending code…"
    }
    pub fn code_sent() -> &'static str {
        "Code sent — check your mailbox (or the API logs in dev)."
    }
    pub fn code_6_digits() -> &'static str {
        "The login code is 6 digits."
    }
    pub fn verifying() -> &'static str {
        "Verifying code…"
    }
    pub fn signed_in() -> &'static str {
        "Signed in."
    }
    pub fn session_save_failed() -> &'static str {
        "Could not save the session on disk."
    }
    pub fn terms_link() -> &'static str {
        "Terms of Service"
    }
    pub fn privacy_link() -> &'static str {
        "Privacy Policy"
    }
    pub const TERMS_URL: &str = "https://factory.ts.net/terms";
    pub const PRIVACY_URL: &str = "https://factory.ts.net/privacy";
}

pub mod home {
    pub fn signed_in_as(email: &str) -> String {
        format!("Signed in as {email}")
    }
    pub fn agents_count(n: usize) -> String {
        format!("{n} agent(s)")
    }
    pub fn keys_count(n: usize) -> String {
        format!("{n} key(s)")
    }
    pub fn last_run(status: impl std::fmt::Display, at: &str) -> String {
        format!("Last run: {status} ({at})")
    }
    pub fn no_run_yet() -> &'static str {
        "No run yet."
    }
    pub fn sign_out() -> &'static str {
        "Sign out"
    }
    pub fn signed_out() -> &'static str {
        "Signed out."
    }
}

pub mod keys {
    pub fn title() -> &'static str {
        "API keys"
    }
    pub fn hint() -> &'static str {
        "The value is never displayed or returned; calls go through the key id."
    }
    pub fn empty() -> &'static str {
        "No key yet."
    }
    pub fn new_key_label() -> &'static str {
        "New key — pick the provider (pricing on its official page)"
    }
    pub fn name_placeholder() -> &'static str {
        "mistral_api_key"
    }
    pub fn value_placeholder() -> &'static str {
        "sk-…"
    }
    pub fn save() -> &'static str {
        "Save key"
    }
    pub fn use_() -> &'static str {
        "Use"
    }
    pub fn delete() -> &'static str {
        "Delete"
    }
    pub fn selected_badge() -> &'static str {
        "SELECTED"
    }
    pub fn row(
        name: &str,
        provider: &str,
        version: impl std::fmt::Display,
        updated: &str,
        selected: bool,
    ) -> String {
        let badge = if selected {
            format!(" — {}", selected_badge())
        } else {
            String::new()
        };
        format!("{name} ({provider}) — key v{version}, updated on {updated}{badge}")
    }
    pub fn pick_provider_first() -> &'static str {
        "Pick a provider for this key first."
    }
    pub fn pick_provider() -> &'static str {
        "Select a provider"
    }
    pub fn name_value_required() -> &'static str {
        "Name and value required."
    }
    pub fn saving() -> &'static str {
        "Saving (encrypted server-side)…"
    }
    pub fn saved(name: &str) -> String {
        format!("Secret \"{name}\" saved (encrypted, never displayed).")
    }
    pub fn deleting() -> &'static str {
        "Deleting key…"
    }
    pub fn deleted() -> &'static str {
        "Key deleted."
    }
    pub fn selected() -> &'static str {
        "Key selected for upcoming calls."
    }
}

pub mod model {
    pub fn title() -> &'static str {
        "Model call"
    }
    pub fn hint() -> &'static str {
        "The key is sent to the server, never to the client."
    }
    pub fn prompt_placeholder() -> &'static str {
        "Write a haiku about Rust"
    }
    pub fn call() -> &'static str {
        "Call model"
    }
    pub fn need_key() -> &'static str {
        "Select an API key first."
    }
    pub fn enter_prompt() -> &'static str {
        "Enter a prompt."
    }
    pub fn calling() -> &'static str {
        "Calling the model via the API (key decrypted server-side)…"
    }
    pub fn meta(
        model: &str,
        input: impl std::fmt::Display,
        output: impl std::fmt::Display,
        ms: impl std::fmt::Display,
    ) -> String {
        format!(
            "{model} — {input} tokens in / {output} out — {ms} ms — cost logged in events (pricing on the provider's official page)"
        )
    }
    pub fn logged() -> &'static str {
        "Call logged in events (category=model)."
    }
}

pub mod channels {
    pub fn title() -> &'static str {
        "Channels"
    }
    pub fn list_title() -> &'static str {
        "Channels"
    }
    pub fn placeholder() -> &'static str {
        "Message #channel — mention an agent with <@id>"
    }
    pub fn send() -> &'static str {
        "Send"
    }
    pub fn pick_channel() -> &'static str {
        "Pick a channel first."
    }
}

pub mod agents {
    pub fn title() -> &'static str {
        "Agents"
    }
    pub fn empty() -> &'static str {
        "No agent yet. Create one below."
    }
    pub fn run_input_label() -> &'static str {
        "Input for the next run"
    }
    pub fn run_input_placeholder() -> &'static str {
        "run input"
    }
    pub fn new_agent_label() -> &'static str {
        "New agent (name + mission)"
    }
    pub fn name_placeholder() -> &'static str {
        "agent name"
    }
    pub fn mission_placeholder() -> &'static str {
        "mission (sent as the system prompt to the model)"
    }
    pub fn create() -> &'static str {
        "Create agent"
    }
    pub fn launch_run() -> &'static str {
        "Launch run"
    }
    pub fn row(name: &str, mission: &str, status: &str) -> String {
        format!("{name} — {mission} ({status})")
    }
    pub fn give_name() -> &'static str {
        "Give the agent a name."
    }
    pub fn creating(name: &str) -> String {
        format!("Creating agent \"{name}\"…")
    }
    pub fn created(name: &str) -> String {
        format!("Agent \"{name}\" created.")
    }
    pub fn latest_run() -> &'static str {
        "Latest run"
    }
    pub fn recent_runs() -> &'static str {
        "Recent runs"
    }
    pub fn no_run() -> &'static str {
        "No run yet."
    }
    pub fn run_row(status: impl std::fmt::Display, kind: &str, at: &str) -> String {
        format!("run {status} — {kind} — {at}")
    }
    pub fn need_key() -> &'static str {
        "Select an API key first."
    }
    pub fn enter_input() -> &'static str {
        "Enter an input for the run."
    }
    pub fn launching() -> &'static str {
        "Run launched (agent → model, logged)…"
    }
    pub fn run_meta(
        run: impl std::fmt::Display,
        model: &str,
        input: impl std::fmt::Display,
        output: impl std::fmt::Display,
        ms: impl std::fmt::Display,
    ) -> String {
        format!("run {run} — {model} — {input} tokens in / {output} out — {ms} ms (cost logged in events)")
    }
    pub fn run_finished() -> &'static str {
        "Run finished, logged (run.started + model.call)."
    }
}

/// Error translations: the API sends a stable `code` (see `shared::error::codes`).
/// The screen shows ONLY the translated text — never the raw `detail` (which may
/// contain Rust internals): unknown codes log the detail and show a generic message.
pub mod errors {
    use shared::error::{codes, AppError};

    /// Generic fallback shown for untranslated codes (the raw detail goes to the logs).
    pub fn generic() -> &'static str {
        "Something went wrong. Please try again."
    }

    #[must_use]
    pub fn display(err: &AppError) -> String {
        if let Some(text) = translate(err.code()) {
            return text;
        }
        tracing::warn!(code = err.code(), detail = %err, "untranslated API error code");
        generic().to_string()
    }

    #[must_use]
    pub fn translate(code: &str) -> Option<String> {
        let text = match code {
            codes::AUTH_MISSING_HEADER => "Missing Authorization header.",
            codes::AUTH_BAD_FORMAT => "Expected a Bearer token.",
            codes::AUTH_TOKEN_INVALID | codes::REFRESH_INVALID => {
                "Session expired, please sign in again."
            }
            codes::AUTH_NO_WORKSPACE => "No workspace for this account.",
            codes::AUTH_USERNAME_INVALID => {
                "Username must be 3-30 chars: lowercase letters, digits, _ or -."
            }
            codes::AUTH_USERNAME_TAKEN => "This username is already taken.",
            codes::OTP_TOO_MANY_ATTEMPTS => "Too many attempts, request a new code.",
            codes::OTP_INVALID => "Invalid or expired code.",
            codes::EMAIL_SEND_FAILED => "The login email could not be sent.",
            codes::SECRET_NOT_FOUND => "This key does not exist (anymore).",
            codes::SECRET_INVALID => "This key is invalid.",
            codes::AGENT_NOT_FOUND => "This agent does not exist (anymore).",
            codes::RUN_NOT_FOUND => "This run does not exist (anymore).",
            codes::PROVIDER_UNKNOWN => "Unknown provider.",
            codes::PROVIDER_CALL_FAILED => "The provider call failed.",
            codes::VALIDATION => "Invalid request — check the fields and try again.",
            codes::NOT_FOUND => "Not found.",
            codes::UNAUTHORIZED => "Unauthorized.",
            codes::FORBIDDEN => "Forbidden.",
            _ => return None,
        };
        Some(text.to_string())
    }
}
