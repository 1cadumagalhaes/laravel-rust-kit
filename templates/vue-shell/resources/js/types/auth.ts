/**
 * Inertia page prop contracts for `kit-auth`.
 *
 * Generated DTOs are re-exported verbatim from `./generated/auth`. Only pages
 * that do not yet have a `ts-rs` struct in Rust define tiny local interfaces.
 */
export type {
  AuthPublicConfigDto,
  LoginPageProps,
  MagicLinkPageMode,
  MagicLinkPageProps,
  MfaChallengePageProps,
  PasskeyDto,
  RegisterPageProps,
  SecuritySettingsPageProps,
  SessionDto,
  SocialProviderDto,
} from './generated/auth';

export interface ForgotPasswordPageProps {
  /** Whether the sign-in page is available. */
  canLogin: boolean;
  /** One-request status message confirming that a link was sent. */
  status?: string | null;
}

export interface ResetPasswordPageProps {
  /** One-time reset token from the e-mailed link. */
  token: string;
  /** E-mail address the reset link was sent to. */
  email: string;
  /** Whether the sign-in page is available. */
  canLogin: boolean;
  /** One-request status message. */
  status?: string | null;
}

export interface VerifyEmailPageProps {
  /** Whether the actor's e-mail address is already verified. */
  verified: boolean;
  /** One-request status message confirming that a new link was sent. */
  status?: string | null;
}
