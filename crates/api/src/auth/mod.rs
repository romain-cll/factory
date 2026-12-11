//! Login par OTP email (Resend). Un compte, un workspace perso, une session, un device.

pub mod email;
pub mod otp;

pub mod handlers;

pub use email::{EmailSender, LogSender, ResendSender};
pub use handlers::{refresh, request_code, username_available, verify_code};
