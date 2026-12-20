export const EMAIL_REGEX = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/;

export function isValidEmail(value: string): boolean {
  return EMAIL_REGEX.test(value.trim());
}

export type PasswordStrengthLevel = 'weak' | 'fair' | 'good' | 'strong';

export interface PasswordRules {
  minLength: boolean;
  uppercase: boolean;
  lowercase: boolean;
  numberOrSymbol: boolean;
}

export interface PasswordStrengthResult {
  score: 0 | 1 | 2 | 3 | 4;
  level: PasswordStrengthLevel;
  rules: PasswordRules;
}

export function evaluatePasswordStrength(password: string): PasswordStrengthResult {
  const rules: PasswordRules = {
    minLength: password.length >= 8,
    uppercase: /[A-Z]/.test(password),
    lowercase: /[a-z]/.test(password),
    numberOrSymbol: /[^A-Za-z]/.test(password),
  };

  const score = (Number(rules.minLength) +
    Number(rules.uppercase) +
    Number(rules.lowercase) +
    Number(rules.numberOrSymbol)) as 0 | 1 | 2 | 3 | 4;

  let level: PasswordStrengthLevel;
  if (score <= 1) {
    level = 'weak';
  } else if (score === 2) {
    level = 'fair';
  } else if (score === 3) {
    level = 'good';
  } else {
    level = 'strong';
  }

  return { score, level, rules };
}
