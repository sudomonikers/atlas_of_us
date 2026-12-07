import { useSyncExternalStore } from 'react';

export interface Person {
  id: string;
  phone: string;
  first_name: string;
  last_name: string;
  email: string;
  birthday: string; //YYYY-MM-DD
  username: string;
  public: boolean; //whether anyone can see their profile at /u/{username}
  admin: boolean; //set by hand in the graph, unlocks /admin
}

//their settings in the app, kept on their account and sent with them when they log in
export interface Config {
  abilities_intro_seen: boolean; //whether they've been through the story that opens Abilities
  personality_intro_seen: boolean; //whether they've been through the story that opens Personality
  scene_start_note_hidden: boolean; //whether they've turned off the note on getting the most out of a scene
  sms_reminders: boolean; //whether they've agreed to reminders by text
}

export interface NewPerson extends Omit<Person, 'id' | 'public' | 'admin'> {
  password: string;
  code: string; //the one texted to their phone by sendCode
}

interface SignedIn {
  person: Person;
  config: Config;
}

interface AuthResponse extends SignedIn {
  token: string;
  refresh_token: string;
  expires_at: string;
}

//the access token sent with every request, which runs out within the hour, and the refresh token that gets the next one
const TOKEN_KEY = 'atlas.token';
const REFRESH_KEY = 'atlas.refresh';
const TOKEN_HEADER = 'X-Atlas-Token';

async function sha256(text: string) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, '0')).join('');
}

const RETRY_MS = 500;
//how long a GET or PUT waits for a response before it's sent again. The api answers in well under a second, and a
//request sent down a dead connection otherwise hangs until the OS gives up on it, which takes minutes
const TIMEOUT_MS = 15_000;

//calls the api with the stored token, if any. Failures throw with the api's message.
//A GET, PUT, PATCH or DELETE that gets no response at all, or none within TIMEOUT_MS, is sent once more: a browser
//waking from sleep, back from another app, or idle for a while can send the first request down a connection that died
//while it was away. They're safe to repeat, and POSTs never are.
//A request refused with a 401 because its token ran out is sent again with the next one, from refresh
export async function request<T>(method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE', path: string, body?: unknown): Promise<T> {
  const token = localStorage.getItem(TOKEN_KEY);
  let res = await send(method, path, body, token);
  if (res.status === 401 && token) {
    const next = await refresh();
    if (next) res = await send(method, path, body, next);
  }
  //the api's 4xx messages are written for users. Anything else could be a raw error, so it's never shown
  if (res.status >= 500) throw new Error("Something broke on my end, not yours. Try again?");
  if (!res.ok) throw new Error((await res.text()) || 'Something went sideways. Try again?');
  return res.status === 204 ? (undefined as T) : res.json();
}

async function send(method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE', path: string, body: unknown, token: string | null) {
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
      throw new Error("I can't reach my server. Give it a moment and try again.");
    });
}

//gets the next access token with the refresh token, once however many requests ask at the same time. A refresh token
//that's been revoked or has run out logs them out, and gives back null
let refreshing: Promise<string | null> | undefined;
function refresh() {
  refreshing ??= (async () => {
    const refresh_token = localStorage.getItem(REFRESH_KEY);
    if (!refresh_token) return signedOut();
    const res = await send('POST', '/auth/refresh', { refresh_token }, null).catch(() => undefined);
    if (!res) return null; //unreachable, so they stay logged in and the request fails as it is
    if (!res.ok) return signedOut();
    const { token } = (await res.json()) as { token: string };
    localStorage.setItem(TOKEN_KEY, token);
    return token;
  })().finally(() => {
    refreshing = undefined;
  });
  return refreshing;
}

function signedOut() {
  localStorage.removeItem(TOKEN_KEY);
  localStorage.removeItem(REFRESH_KEY);
  setSession({ status: 'anonymous' });
  return null;
}

const authenticate = async (path: string, body: unknown) => {
  const { token, refresh_token, person, config } = await request<AuthResponse>('POST', path, body);
  localStorage.setItem(TOKEN_KEY, token);
  localStorage.setItem(REFRESH_KEY, refresh_token);
  setSession({ status: 'authenticated', person, config });
  return person;
};

export const login = (phone: string, password: string) => authenticate('/auth/login', { phone, password });

//texts a one-time code to the phone they're signing up with. It's good until expires_at
export const sendCode = (phone: string) => request<{ expires_at: string }>('POST', '/auth/send-code', { phone });

export const createUser = (person: NewPerson) => authenticate('/auth/create-user', person);

//texts a one-time code to the phone of the account whose password they've forgotten. It's good until expires_at
export const sendResetCode = (phone: string) => request<{ expires_at: string }>('POST', '/auth/send-reset-code', { phone });

//sets a new password with the code from sendResetCode, logs them out everywhere else, and logs them in here
export const resetPassword = (phone: string, code: string, password: string) =>
  authenticate('/auth/reset-password', { phone, code, password });

//opts the profile in or out of being seen by anyone. Private by default
export const setPublic = async (on: boolean) => {
  const person = await request<Person>('PUT', '/profile/public', { public: on });
  if (session.status === 'authenticated') setSession({ ...session, person });
  return person;
};

//changes some of the logged in person's settings. The change shows straight away, and the api's answer replaces it
export const setConfig = async (changes: Partial<Config>) => {
  if (session.status === 'authenticated') setSession({ ...session, config: { ...session.config, ...changes } });
  const config = await request<Config>('PATCH', '/operations/settings', changes);
  if (session.status === 'authenticated') setSession({ ...session, config });
};

//ends this session on the api and forgets its tokens. They're forgotten even when the api can't be reached
export const logout = async () => {
  const refresh_token = localStorage.getItem(REFRESH_KEY);
  if (refresh_token) await request('POST', '/auth/logout', { refresh_token }).catch(() => {});
  signedOut();
};

/* ---------------------------------------------------------------------------------------------
 * session: who is logged in, shared by every component through useSession
 * ------------------------------------------------------------------------------------------- */

export type Session = { status: 'checking' } | { status: 'anonymous' } | ({ status: 'authenticated' } & SignedIn);

let session: Session = localStorage.getItem(TOKEN_KEY) ? { status: 'checking' } : { status: 'anonymous' };
const listeners = new Set<() => void>();

function setSession(next: Session) {
  session = next;
  listeners.forEach((listener) => listener());
}

//a stored token is checked once when the app loads, refreshed if it's run out; one that can't be is thrown away
if (session.status === 'checking') {
  request<SignedIn>('GET', '/auth/me')
    .then((me) => setSession({ status: 'authenticated', ...me }))
    .catch(() => signedOut());
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const useSession = () => useSyncExternalStore(subscribe, () => session);

//the logged in person's settings, undefined for anyone logged out
export const useConfig = () => {
  const current = useSession();
  return current.status === 'authenticated' ? current.config : undefined;
};

//the logged in person's settings as they stand, for reading outside a render, such as in a callback
export const currentConfig = () => (session.status === 'authenticated' ? session.config : undefined);
