/**
 * Minimal CSRF and WebAuthn JSON encoding helpers for `kit-auth` endpoints.
 * Keeps `webauthn-rs` ceremony calls strictly typed with zero external deps.
 */

export function csrfHeaders(): Record<string, string> {
  const headers: Record<string, string> = {
    Accept: 'application/json',
    'Content-Type': 'application/json',
  };
  if (typeof document !== 'undefined') {
    const token = document
      .querySelector('meta[name="csrf-token"]')
      ?.getAttribute('content');
    if (token && token.trim() !== '') {
      headers['X-CSRF-TOKEN'] = token;
    }
  }
  return headers;
}

export function extractErrorMessage(payload: unknown, fallback: string): string {
  if (typeof payload === 'object' && payload !== null) {
    const record = payload as Record<string, unknown>;
    if (typeof record.message === 'string' && record.message.trim() !== '') {
      return record.message;
    }
    if (typeof record.error === 'string' && record.error.trim() !== '') {
      return record.error;
    }
  }
  return fallback;
}

function base64UrlToBytes(input: string): ArrayBuffer {
  const normalized = input.replace(/-/g, '+').replace(/_/g, '/');
  const padded = normalized.padEnd(normalized.length + ((4 - (normalized.length % 4)) % 4), '=');
  const binary = atob(padded);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes.buffer;
}

function bytesToBase64Url(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = '';
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function unwrapPublicKeyPayload(options: unknown): Record<string, unknown> {
  if (isRecord(options) && isRecord(options.publicKey)) {
    return options.publicKey;
  }
  if (isRecord(options)) {
    return options;
  }
  throw new Error('Invalid passkey ceremony options.');
}

function decodeCredentialDescriptors(
  raw: unknown,
): PublicKeyCredentialDescriptor[] | undefined {
  if (!Array.isArray(raw)) {
    return undefined;
  }
  const list: PublicKeyCredentialDescriptor[] = [];
  for (const entry of raw) {
    if (!isRecord(entry) || typeof entry.id !== 'string') {
      continue;
    }
    list.push({
      id: base64UrlToBytes(entry.id),
      type: 'public-key',
      transports: Array.isArray(entry.transports)
        ? (entry.transports.filter((t): t is AuthenticatorTransport => typeof t === 'string'))
        : undefined,
    });
  }
  return list;
}

export function isWebAuthnSupported(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.PublicKeyCredential !== 'undefined' &&
    typeof navigator.credentials?.create === 'function' &&
    typeof navigator.credentials?.get === 'function'
  );
}

export function toRequestOptions(options: unknown): PublicKeyCredentialRequestOptions {
  const raw = unwrapPublicKeyPayload(options);
  if (typeof raw.challenge !== 'string') {
    throw new Error('Missing passkey challenge.');
  }
  const request: PublicKeyCredentialRequestOptions = {
    challenge: base64UrlToBytes(raw.challenge),
    allowCredentials: decodeCredentialDescriptors(raw.allowCredentials),
  };
  if (typeof raw.rpId === 'string') {
    request.rpId = raw.rpId;
  }
  if (typeof raw.timeout === 'number') {
    request.timeout = raw.timeout;
  }
  if (
    raw.userVerification === 'required' ||
    raw.userVerification === 'preferred' ||
    raw.userVerification === 'discouraged'
  ) {
    request.userVerification = raw.userVerification;
  }
  return request;
}

export function toCreationOptions(options: unknown): PublicKeyCredentialCreationOptions {
  const raw = unwrapPublicKeyPayload(options);
  if (typeof raw.challenge !== 'string') {
    throw new Error('Missing passkey challenge.');
  }
  const rawRp = isRecord(raw.rp) ? raw.rp : {};
  const rawUser = isRecord(raw.user) ? raw.user : {};
  if (typeof rawUser.id !== 'string') {
    throw new Error('Missing user identifier for passkey registration.');
  }
  const pubKeyCredParams: PublicKeyCredentialParameters[] = [];
  if (Array.isArray(raw.pubKeyCredParams)) {
    for (const entry of raw.pubKeyCredParams) {
      if (isRecord(entry) && typeof entry.alg === 'number') {
        pubKeyCredParams.push({ type: 'public-key', alg: entry.alg });
      }
    }
  }
  const creation: PublicKeyCredentialCreationOptions = {
    challenge: base64UrlToBytes(raw.challenge),
    rp: {
      name: typeof rawRp.name === 'string' ? rawRp.name : 'Application',
      id: typeof rawRp.id === 'string' ? rawRp.id : undefined,
    },
    user: {
      id: base64UrlToBytes(rawUser.id),
      name: typeof rawUser.name === 'string' ? rawUser.name : '',
      displayName: typeof rawUser.displayName === 'string' ? rawUser.displayName : '',
    },
    pubKeyCredParams,
    excludeCredentials: decodeCredentialDescriptors(raw.excludeCredentials),
  };
  if (typeof raw.timeout === 'number') {
    creation.timeout = raw.timeout;
  }
  if (
    raw.attestation === 'none' ||
    raw.attestation === 'indirect' ||
    raw.attestation === 'direct' ||
    raw.attestation === 'enterprise'
  ) {
    creation.attestation = raw.attestation;
  }
  if (isRecord(raw.authenticatorSelection)) {
    creation.authenticatorSelection =
      raw.authenticatorSelection as AuthenticatorSelectionCriteria;
  }
  return creation;
}

export function serializeAssertionCredential(
  credential: PublicKeyCredential,
): Record<string, unknown> {
  const response = credential.response as AuthenticatorAssertionResponse;
  return {
    id: credential.id,
    rawId: bytesToBase64Url(credential.rawId),
    type: credential.type,
    response: {
      authenticatorData: bytesToBase64Url(response.authenticatorData),
      clientDataJSON: bytesToBase64Url(response.clientDataJSON),
      signature: bytesToBase64Url(response.signature),
      userHandle: response.userHandle ? bytesToBase64Url(response.userHandle) : null,
    },
    extensions: credential.getClientExtensionResults(),
  };
}

export function serializeRegistrationCredential(
  credential: PublicKeyCredential,
): Record<string, unknown> {
  const response = credential.response as AuthenticatorAttestationResponse;
  return {
    id: credential.id,
    rawId: bytesToBase64Url(credential.rawId),
    type: credential.type,
    response: {
      attestationObject: bytesToBase64Url(response.attestationObject),
      clientDataJSON: bytesToBase64Url(response.clientDataJSON),
    },
    extensions: credential.getClientExtensionResults(),
  };
}
