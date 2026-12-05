import { useSyncExternalStore } from 'react';

//the APIs this site calls at /api: atlas-api's /api/auth, where everyone signs in with the same accounts, and
//atlas-data-api for the rest, which checks the same tokens. A login token is kept for this site alone, so people log in
//here with the same phone and password

export interface Person {
  id: string;
  first_name: string;
  last_name: string;
  username: string;
  admin: boolean; //unlocks approving organizations
}

interface SignedIn {
  person: Person;
}

interface AuthResponse extends SignedIn {
  token: string;
  refresh_token: string;
}

//the access token sent with every request, which runs out within the hour, and the refresh token that gets the next one
const TOKEN_KEY = 'atlas.data.token';
const REFRESH_KEY = 'atlas.data.refresh';
const TOKEN_HEADER = 'X-Atlas-Token';
//the main site, where people make an account and add what they know and can do
export const ATLAS = 'https://atlas-of-us.com';

async function sha256(text: string) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('');
}

const RETRY_MS = 500;
//how long a GET waits for a response before it's sent again
const TIMEOUT_MS = 15_000;

//calls the api with the stored token, if any. Failures throw with a message to show. A GET that gets no response, or
//none in time, is sent once more, since a connection can die while a tab is in the background. POSTs never are.
//A request refused with a 401 because its token ran out is sent again with the next one, from refresh.
//CloudFront signs requests to the api, and a signed request needs the hash of its body
export async function request<T>(method: 'GET' | 'POST' | 'DELETE', path: string, body?: unknown): Promise<T> {
  const token = readToken(TOKEN_KEY);
  let res = await send(method, path, body, token);
  if (res.status === 401 && token) {
    const next = await refresh();
    if (next) res = await send(method, path, body, next);
  }
  //the api's 4xx messages are written for people. Anything else could be a raw error, so it's never shown
  if (res.status >= 500) throw new Error('Something went wrong on our end. Please try again.');
  if (!res.ok) throw new Error((await res.text()) || 'Something went wrong. Please try again.');
  return res.status === 204 ? (undefined as T) : res.json();
}

async function send(method: 'GET' | 'POST' | 'DELETE', path: string, body: unknown, token: string | null) {
  const payload = body === undefined ? '' : JSON.stringify(body);
  const init: RequestInit = {
    method,
    headers: {
      'Content-Type': 'application/json',
      ...(crypto.subtle && { 'x-amz-content-sha256': await sha256(payload) }),
      ...(token && { [TOKEN_HEADER]: token }),
    },
    body: body === undefined ? undefined : payload,
  };
  const attempt = () => fetch(`/api${path}`, method === 'POST' ? init : { ...init, signal: AbortSignal.timeout(TIMEOUT_MS) });
  return attempt()
    .catch((e) => {
      if (method === 'POST') throw e;
      return new Promise((resolve) => setTimeout(resolve, RETRY_MS)).then(attempt);
    })
    .catch(() => {
      throw new Error("We can't reach the server. Check your connection and try again.");
    });
}

//gets the next access token with the refresh token, once however many requests ask at the same time. A refresh token
//that's been revoked or has run out logs them out, and gives back null
let refreshing: Promise<string | null> | undefined;
function refresh() {
  refreshing ??= (async () => {
    const refresh_token = readToken(REFRESH_KEY);
    if (!refresh_token) return signedOut();
    const res = await send('POST', '/auth/refresh', { refresh_token }, null).catch(() => undefined);
    if (!res) return null; //unreachable, so they stay logged in and the request fails as it is
    if (!res.ok) return signedOut();
    const { token } = (await res.json()) as { token: string };
    writeToken(TOKEN_KEY, token);
    return token;
  })().finally(() => {
    refreshing = undefined;
  });
  return refreshing;
}

function signedOut() {
  writeToken(TOKEN_KEY, null);
  writeToken(REFRESH_KEY, null);
  setSession({ status: 'anonymous' });
  return null;
}

//storage can be unavailable, in a private window or with site data blocked, and the app still works without it
function readToken(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeToken(key: string, token: string | null) {
  try {
    if (token) localStorage.setItem(key, token);
    else localStorage.removeItem(key);
  } catch {
    //kept for this page only
  }
}

export const login = async (phone: string, password: string) => {
  const { token, refresh_token, person } = await request<AuthResponse>('POST', '/auth/login', { phone, password });
  writeToken(TOKEN_KEY, token);
  writeToken(REFRESH_KEY, refresh_token);
  setSession({ status: 'authenticated', person });
};

//forgets the tokens straight away, before anything else can be sent with them, and ends the session on the api
export const logout = () => {
  const refresh_token = readToken(REFRESH_KEY);
  signedOut();
  if (refresh_token) request('POST', '/auth/logout', { refresh_token }).catch(() => {});
};

/* ---------------------------------------------------------------------------------------------
 * session: who is logged in, shared by every component through useSession
 * ------------------------------------------------------------------------------------------- */

export type Session = { status: 'checking' } | { status: 'anonymous' } | ({ status: 'authenticated' } & SignedIn);

let session: Session = readToken(TOKEN_KEY) ? { status: 'checking' } : { status: 'anonymous' };
const listeners = new Set<() => void>();

function setSession(next: Session) {
  session = next;
  listeners.forEach((listener) => listener());
}

//a stored token is checked once when the app loads, refreshed if it's run out; one that can't be is thrown away
if (session.status === 'checking') {
  request<SignedIn>('GET', '/auth/me')
    .then((me) => setSession({ status: 'authenticated', person: me.person }))
    .catch(() => signedOut());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const useSession = () => useSyncExternalStore(subscribe, () => session);
