import { useId, useState, type CSSProperties, type FormEvent, type MouseEvent, type ReactNode } from 'react';

import { navigate } from '../router';
import { DatePicker, type DateMessages } from '../shared_components/date-picker';
import { Nav } from '../shared_components/nav';
import { PhoneNumberInput } from '../shared_components/phone-number-input';
import { createUser, login, resetPassword, sendCode, sendResetCode, setConfig } from './api';
import { Checkbox } from '../shared_components/checkbox';
import { AtlasError } from '../shared_components/atlas-error';
import { Dots } from '../shared_components/thinking';

/* ---------------------------------------------------------------------------------------------
 * pages
 * ------------------------------------------------------------------------------------------- */

//the /login, /create-account and /reset-password pages. ?next= is where to go once logged in
export function Auth({ mode }: { mode: 'login' | 'create' | 'reset' }) {
  const next = new URLSearchParams(window.location.search).get('next');
  const safeNext = next?.startsWith('/') && !next.startsWith('//') ? next : '/personality'; //never leave the site
  const onAuthenticated = () => navigate(safeNext);
  const onSwitch = () => navigate(`${mode === 'create' ? '/login' : '/create-account'}${window.location.search}`);
  const onForgot = () => navigate(`/reset-password${window.location.search}`);
  const onLogin = () => navigate(`/login${window.location.search}`);

  if (mode === 'reset') return <ResetPassword onAuthenticated={onAuthenticated} onSwitch={onLogin} />;
  return mode === 'login' ? (
    <Login onAuthenticated={onAuthenticated} onSwitch={onSwitch} onForgot={onForgot} />
  ) : (
    <CreateUser onAuthenticated={onAuthenticated} onSwitch={onSwitch} />
  );
}

interface PageProps {
  onAuthenticated: () => void;
  onSwitch: () => void;
}

function Login({ onAuthenticated, onSwitch, onForgot }: PageProps & { onForgot: () => void }) {
  const [phone, setPhone] = useState('');
  const [password, setPassword] = useState('');
  const submit = useSubmit(() => login(phone, password).then(onAuthenticated));

  return (
    <Page title="Welcome back" error={submit.error}>
      <form style={styles.form} onSubmit={submit.run}>
        <Field label="Phone number" group>
          {(labelId) => <PhoneNumberInput value={phone} onChange={setPhone} labelId={labelId} />}
        </Field>
        <Field label="Password">
          <input style={styles.input} type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} />
        </Field>
        <button className="comic-lift" style={styles.submit} disabled={submit.busy}>
          {submit.busy ? <>Logging in<Dots /></> : 'Log in ▶'}
        </button>
      </form>
      <p style={styles.switch}>
        <button style={styles.link} onClick={onForgot}>
          Forgot your password?
        </button>
      </p>
      <p style={styles.switch}>
        New here?{' '}
        <button style={styles.link} onClick={onSwitch}>
          Create an account
        </button>
      </p>
    </Page>
  );
}

function CreateUser({ onAuthenticated, onSwitch }: PageProps) {
  const [form, setForm] = useState({ first_name: '', last_name: '', username: '', email: '', birthday: '', password: '', confirm: '' });
  const [phone, setPhone] = useState('');
  const [sentTo, setSentTo] = useState<string>(); //the phone the last code was texted to
  const [code, setCode] = useState('');
  const [texting, setTexting] = useState(false);
  const [reminders, setReminders] = useState(false); //reminders by text, which they opt in to
  const set = (key: keyof typeof form) => (e: { target: { value: string } }) => setForm((f) => ({ ...f, [key]: e.target.value }));
  const mismatch = !passwordsMatch(form.password, form.confirm);
  const awaitingCode = !!phone && sentTo === phone; //changing the number means texting the new one

  const text = async () => {
    setTexting(true);
    try {
      await sendCode(phone);
      setSentTo(phone);
      setCode('');
    } finally {
      setTexting(false);
    }
  };

  //the first submit texts them a code, and the one after it creates the account
  const submit = useSubmit(async () => {
    if (mismatch) throw new Error("Those passwords don't match. One of them is lying.");
    if (!awaitingCode) return text();
    const { first_name, last_name, username, email, birthday, password } = form;
    await createUser({ first_name, last_name, username, phone, code, email, birthday, password });
    if (reminders) await setConfig({ sms_reminders: true });
    onAuthenticated();
  });

  return (
    <Page title="Join the Atlas" error={submit.error}>
      <form style={styles.form} onSubmit={submit.run}>
        <div style={styles.row}>
          <Field label="First name">
            <input style={styles.input} autoComplete="given-name" required value={form.first_name} onChange={set('first_name')} />
          </Field>
          <Field label="Last name">
            <input style={styles.input} autoComplete="family-name" required value={form.last_name} onChange={set('last_name')} />
          </Field>
        </div>
        <Field label="Username" hint={`Your profile will be at /u/${form.username.toLowerCase() || '…'}`}>
          <input style={styles.input} autoComplete="username" required minLength={3} maxLength={30} pattern="[A-Za-z0-9_\-]+" value={form.username} onChange={set('username')} />
        </Field>
        <Field label="Phone number" hint="You'll log in with this. We'll text it a code to check it's yours" group>
          {(labelId) => <PhoneNumberInput value={phone} onChange={setPhone} labelId={labelId} />}
        </Field>
        <Field label="Email">
          <input style={styles.input} type="email" autoComplete="email" required value={form.email} onChange={set('email')} />
        </Field>
        <Field label="Birthday" group>
          {(labelId) => (
            <DatePicker
              value={form.birthday}
              onChange={(birthday) => setForm((f) => ({ ...f, birthday }))}
              labelId={labelId}
              messages={BIRTHDAY_MESSAGES}
              autoComplete="bday"
              opensYearsBack={25}
            />
          )}
        </Field>
        <div style={styles.row}>
          <Field label="Password" hint="At least 8 characters">
            <input style={styles.input} type="password" autoComplete="new-password" required minLength={8} maxLength={128} value={form.password} onChange={set('password')} />
          </Field>
          <Field label="Confirm password" error={mismatch ? "Doesn't match yet" : undefined}>
            <input style={styles.input} type="password" autoComplete="new-password" required aria-invalid={mismatch} value={form.confirm} onChange={set('confirm')} />
          </Field>
        </div>
        {awaitingCode && (
          <Field label="Code from your text" hint="It's good for 10 minutes">
            <input
              style={styles.input}
              inputMode="numeric"
              autoComplete="one-time-code"
              required
              autoFocus
              pattern="[0-9]{6}"
              maxLength={6}
              value={code}
              onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))}
            />
          </Field>
        )}
        {awaitingCode && (
          <p style={styles.resend}>
            No text?{' '}
            <button type="button" style={styles.link} disabled={submit.busy} onClick={(e) => submit.run(e, text)}>
              Send a new code
            </button>
          </p>
        )}
        <div style={styles.optIn}>
          <Checkbox checked={reminders} onChange={setReminders} label="Text me reminders about my Atlas" />
          <span style={styles.hint}>
            Optional. Occasional reminders, such as a chapter you haven't finished. Message frequency varies. Message and
            data rates may apply. Reply STOP to stop, HELP for help.
          </span>
        </div>
        <p style={styles.consent}>
          By creating an account you agree to our <LegalLink to="/terms">Terms of Service</LegalLink> and{' '}
          <LegalLink to="/privacy">Privacy Policy</LegalLink>, and to get a one-time code by text to check your phone.
        </p>
        <button className="comic-lift" style={styles.submit} disabled={submit.busy || mismatch}>
          {texting ? (
            <>Texting your code<Dots /></>
          ) : submit.busy ? (
            <>Creating your account<Dots /></>
          ) : awaitingCode ? (
            'Create account ▶'
          ) : (
            'Text me a code ▶'
          )}
        </button>
      </form>
      <p style={styles.switch}>
        Already have an account?{' '}
        <button style={styles.link} onClick={onSwitch}>
          Log in
        </button>
      </p>
    </Page>
  );
}

//the code is texted to the account's phone, and the one after it sets the new password and logs them in
function ResetPassword({ onAuthenticated, onSwitch }: PageProps) {
  const [phone, setPhone] = useState('');
  const [sentTo, setSentTo] = useState<string>(); //the phone the last code was texted to
  const [code, setCode] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [texting, setTexting] = useState(false);
  const mismatch = !passwordsMatch(password, confirm);
  const awaitingCode = !!phone && sentTo === phone; //changing the number means texting the new one

  const text = async () => {
    setTexting(true);
    try {
      await sendResetCode(phone);
      setSentTo(phone);
      setCode('');
    } finally {
      setTexting(false);
    }
  };

  const submit = useSubmit(async () => {
    if (!awaitingCode) return text();
    if (mismatch) throw new Error("Those passwords don't match. One of them is lying.");
    await resetPassword(phone, code, password);
    onAuthenticated();
  });

  return (
    <Page title="New password" error={submit.error}>
      <form style={styles.form} onSubmit={submit.run}>
        <Field label="Phone number" hint="The one you log in with. We'll text it a code" group>
          {(labelId) => <PhoneNumberInput value={phone} onChange={setPhone} labelId={labelId} />}
        </Field>
        {awaitingCode && (
          <>
            <Field label="Code from your text" hint="It's good for 10 minutes">
              <input
                style={styles.input}
                inputMode="numeric"
                autoComplete="one-time-code"
                required
                autoFocus
                pattern="[0-9]{6}"
                maxLength={6}
                value={code}
                onChange={(e) => setCode(e.target.value.replace(/\D/g, ''))}
              />
            </Field>
            <p style={styles.resend}>
              No text?{' '}
              <button type="button" style={styles.link} disabled={submit.busy} onClick={(e) => submit.run(e, text)}>
                Send a new code
              </button>
            </p>
            <div style={styles.row}>
              <Field label="New password" hint="At least 8 characters">
                <input style={styles.input} type="password" autoComplete="new-password" required minLength={8} maxLength={128} value={password} onChange={(e) => setPassword(e.target.value)} />
              </Field>
              <Field label="Confirm password" error={mismatch ? "Doesn't match yet" : undefined}>
                <input style={styles.input} type="password" autoComplete="new-password" required aria-invalid={mismatch} value={confirm} onChange={(e) => setConfirm(e.target.value)} />
              </Field>
            </div>
          </>
        )}
        <button className="comic-lift" style={styles.submit} disabled={submit.busy || (awaitingCode && mismatch)}>
          {texting ? (
            <>Texting your code<Dots /></>
          ) : submit.busy ? (
            <>Setting your password<Dots /></>
          ) : awaitingCode ? (
            'Set password ▶'
          ) : (
            'Text me a code ▶'
          )}
        </button>
      </form>
      <p style={styles.switch}>
        Remembered it?{' '}
        <button style={styles.link} onClick={onSwitch}>
          Log in
        </button>
      </p>
    </Page>
  );
}

//a link to the terms or the privacy policy, opened in a new tab so the form they're filling in stays put
function LegalLink({ to, children }: { to: string; children: ReactNode }) {
  return (
    <a href={to} target="_blank" rel="noreferrer" style={styles.legalLink}>
      {children}
    </a>
  );
}

//only complains once they've started typing the confirmation
function passwordsMatch(password: string, confirm: string) {
  return !confirm || password === confirm;
}

//runs a form submission, or another action given to run, tracking whether it's in flight and the error message if it fails
function useSubmit(action: () => Promise<unknown>) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const run = async (e: FormEvent | MouseEvent, act = action) => {
    e.preventDefault();
    setBusy(true);
    setError(undefined);
    try {
      await act();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, run };
}

function Page({ title, error, children }: { title: string; error?: string; children: ReactNode }) {
  return (
    <div style={styles.page} className="comic-page">
      <Nav />
      <main style={styles.card} className="comic-panel comic-pop">
        <h1 style={styles.title} className="comic-title">
          {title}
        </h1>
        {error && <AtlasError message={error} style={{ marginBottom: 14 }} />}
        {children}
      </main>
    </div>
  );
}

type FieldProps = { label: string; hint?: string; error?: string } & (
  | { group?: false; children: ReactNode }
  //several controls under one label (a <label> can only hold one), labeled by id instead
  | { group: true; children: (labelId: string) => ReactNode }
);

function Field({ label, hint, error, group, children }: FieldProps) {
  const labelId = useId();
  const footer = error ? <span style={styles.fieldError}>{error}</span> : hint && <span style={styles.hint}>{hint}</span>;

  return group ? (
    <div style={styles.field}>
      <span id={labelId} style={styles.label}>
        {label}
      </span>
      {children(labelId)}
      {footer}
    </div>
  ) : (
    <label style={styles.field}>
      <span style={styles.label}>{label}</span>
      {children}
      {footer}
    </label>
  );
}

//what the birthday box says about a date it can't take
const BIRTHDAY_MESSAGES: DateMessages = {
  future: "Born in the future? Bold. Try a date that's already happened.",
  tooEarly: (year) => `Your birthday has to be after ${year}.`,
};

/* ---------------------------------------------------------------------------------------------
 * styles
 * ------------------------------------------------------------------------------------------- */

const gunmetal = 'var(--gunmetal-black)';
const brownRed = 'var(--brown-red)';
const ivory = 'var(--ivory-white)';
const comic = 'var(--font-comic)';
const rounded = '14px 8px 16px 10px / 8px 16px 10px 14px';

const styles: Record<string, CSSProperties> = {
  page: {
    minHeight: '100svh',
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'center',
    gap: 20,
    padding: '32px 16px 40px',
  },
  card: {
    width: 'min(520px, 100%)',
    margin: 'auto 0', //centered in the space under the nav
    padding: '28px 30px 22px',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': 'var(--pale-blue)',
    '--tilt': '-0.5deg',
  } as CSSProperties,
  title: {
    fontSize: 'clamp(40px, 9vw, 56px)',
    marginBottom: 18,
  },
  form: {
    display: 'flex',
    flexDirection: 'column',
    gap: 14,
  },
  row: {
    display: 'grid',
    gridTemplateColumns: 'repeat(auto-fit, minmax(180px, 1fr))',
    gap: 14,
  },
  field: {
    display: 'flex',
    flexDirection: 'column',
    gap: 4,
  },
  label: {
    fontFamily: comic,
    fontSize: 20,
    letterSpacing: 0.5,
  },
  input: {
    width: '100%',
    minWidth: 0,
    padding: '8px 12px',
    fontSize: 20,
    background: ivory,
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: rounded,
    outlineColor: brownRed,
  },
  hint: {
    fontSize: 15,
    opacity: 0.65,
  },
  optIn: {
    display: 'flex',
    flexDirection: 'column',
    gap: 4,
  },
  consent: {
    margin: 0,
    fontSize: 15,
  },
  legalLink: {
    color: brownRed,
    fontWeight: 700,
  },
  fieldError: {
    fontSize: 15,
    color: brownRed,
  },
  submit: {
    marginTop: 6,
    padding: '6px 18px',
    background: brownRed,
    color: ivory,
    border: `3px solid ${gunmetal}`,
    borderRadius: rounded,
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: comic,
    fontSize: 26,
    letterSpacing: 1.5,
  },
  resend: {
    marginTop: -8,
    fontSize: 16,
  },
  switch: {
    marginTop: 16,
    textAlign: 'center',
    fontSize: 18,
  },
  link: {
    padding: 0,
    background: 'none',
    border: 'none',
    color: brownRed,
    textDecoration: 'underline',
    cursor: 'pointer',
  },
};
