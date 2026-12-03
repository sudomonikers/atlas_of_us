import { useEffect, useState, type CSSProperties, type FormEvent } from 'react';
import { AtlasError } from '../shared_components/atlas-error';
import { brownRed, comic, gunmetal, ivory } from '../shared_components/palette';
import { checkout, getKeys, makeKey, revokeKey, type ApiKey } from './api';

const day = (at: string) => new Date(at).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' });

//the Credits page's section for connecting a person's own agents: their API keys, making one (shown once, with the
//line that adds the Atlas to Claude Code), and revoking one. Agent access comes with the subscription: without one
//they're offered it in place of making a key, and keep their list to revoke from
export function ApiKeys({ subscribed, canSubscribe }: { subscribed: boolean; canSubscribe: boolean }) {
  const [keys, setKeys] = useState<ApiKey[]>();
  const [name, setName] = useState('');
  const [made, setMade] = useState<{ id: string; key: string }>(); //the key just made, until they're done copying it
  const [copied, setCopied] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    getKeys().then(setKeys, (e: Error) => setError(e.message));
  }, []);

  const make = (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    setError(undefined);
    makeKey(name.trim())
      .then(({ key, api_key }) => {
        setMade({ id: api_key.id, key });
        setCopied(undefined);
        setName('');
        setKeys((current) => [api_key, ...(current ?? [])]);
      })
      .catch((e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };

  const revoke = (key: ApiKey) => {
    if (!window.confirm(`Revoke "${key.name}"? Anything using it stops reaching your Atlas.`)) return;
    setError(undefined);
    revokeKey(key.id)
      .then(() => {
        setKeys((current) => current?.filter((k) => k.id !== key.id));
        setMade((shown) => (shown?.id === key.id ? undefined : shown));
      })
      .catch((e: Error) => setError(e.message));
  };

  const copy = (what: string, text: string) =>
    navigator.clipboard.writeText(text).then(() => setCopied(what), () => setError("I couldn't copy that. Select it and copy it yourself?"));

  const server = `${window.location.origin}/mcp`;
  const setup = made && `claude mcp add --transport http atlas ${server} --header "Authorization: Bearer ${made.key}"`;

  return (
    <section style={styles.section} aria-label="Your agents">
      <h2 style={styles.heading}>Your agents</h2>
      <p style={styles.text}>
        Connect Claude Code, Cursor or your own code to your Atlas. With a key, they can read everything you see here:
        your personality, skills, topics, abilities, network and summaries. They can't change anything.
      </p>

      {made && (
        <div className="comic-panel" style={styles.made} role="status">
          <strong style={styles.name}>Your new key</strong>
          <span style={styles.text}>Copy it now. This is the only time I'll show it.</span>
          <div style={styles.copyRow}>
            <code style={styles.code}>{made.key}</code>
            <button className="comic-lift" style={styles.secondary} onClick={() => copy('key', made.key)}>
              {copied === 'key' ? 'Copied' : 'Copy'}
            </button>
          </div>
          <span style={styles.text}>To add your Atlas to Claude Code, run:</span>
          <div style={styles.copyRow}>
            <code style={styles.code}>{setup}</code>
            <button className="comic-lift" style={styles.secondary} onClick={() => copy('setup', setup!)}>
              {copied === 'setup' ? 'Copied' : 'Copy'}
            </button>
          </div>
          <span style={styles.small}>Other agents take the server's address, {server}, and the key as a bearer token.</span>
          <button className="comic-lift" style={styles.secondary} onClick={() => setMade(undefined)}>
            I've copied it
          </button>
        </div>
      )}

      {subscribed ? (
        <form style={styles.form} onSubmit={make}>
          <input
            style={styles.input}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Name it for the agent, like Claude Code on my laptop"
            maxLength={60}
            aria-label="Key name"
          />
          <button className="comic-lift" style={styles.primary} disabled={!name.trim() || busy}>
            {busy ? 'Making it' : 'Make a key'}
          </button>
        </form>
      ) : (
        <div style={styles.form}>
          <p style={styles.text}>Connecting your agents comes with Unlimited.</p>
          {canSubscribe && (
            <button className="comic-lift" style={styles.primary} onClick={() => checkout('subscription').catch((e: Error) => setError(e.message))}>
              Subscribe
            </button>
          )}
        </div>
      )}

      {keys && keys.length > 0 && (
        <ul style={styles.list}>
          {keys.map((k) => (
            <li key={k.id} className="comic-panel" style={styles.key}>
              <div style={styles.keyText}>
                <strong style={styles.keyName}>{k.name}</strong>
                <span style={styles.small}>
                  <code>{k.prefix}...</code> · made {day(k.created_at)} ·{' '}
                  {k.last_used_at ? `last used ${day(k.last_used_at)}` : 'not used yet'}
                </span>
              </div>
              <button className="comic-lift" style={styles.secondary} onClick={() => revoke(k)}>
                Revoke
              </button>
            </li>
          ))}
        </ul>
      )}

      {error && <AtlasError message={error} style={styles.error} />}
    </section>
  );
}

const styles: Record<string, CSSProperties> = {
  section: {
    maxWidth: 760,
    margin: '0 auto 36px',
  },
  heading: {
    margin: '0 0 14px',
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 34,
    letterSpacing: 1,
    color: gunmetal,
  },
  text: {
    margin: 0,
    fontSize: 18,
    lineHeight: 1.4,
  },
  small: {
    fontSize: 14,
    opacity: 0.75,
  },
  made: {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'flex-start',
    gap: 10,
    margin: '18px 0',
    padding: '18px 22px',
    boxSizing: 'border-box',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': 'var(--pale-cinnamon)',
  } as CSSProperties,
  name: {
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 26,
    letterSpacing: 1,
    color: brownRed,
  },
  copyRow: {
    display: 'flex',
    alignItems: 'center',
    gap: 10,
    width: '100%',
  },
  code: {
    flex: 1,
    minWidth: 0,
    padding: '6px 10px',
    background: ivory,
    border: `2px solid ${gunmetal}`,
    borderRadius: 6,
    fontSize: 14,
    overflowWrap: 'anywhere',
  },
  form: {
    display: 'flex',
    flexWrap: 'wrap',
    gap: 12,
    margin: '18px 0',
  },
  input: {
    flex: '1 1 280px',
    padding: '8px 12px',
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    background: '#fff',
    font: 'inherit',
    fontSize: 17,
  },
  list: {
    listStyle: 'none',
    margin: 0,
    padding: 0,
    display: 'flex',
    flexDirection: 'column',
    gap: 12,
  },
  key: {
    display: 'flex',
    alignItems: 'center',
    gap: 16,
    padding: '12px 18px',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': ivory,
  } as CSSProperties,
  keyText: {
    flex: 1,
    display: 'flex',
    flexDirection: 'column',
    gap: 2,
    minWidth: 0,
  },
  keyName: {
    fontSize: 18,
    color: gunmetal,
  },
  primary: {
    padding: '6px 20px',
    background: brownRed,
    color: ivory,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: comic,
    fontSize: 22,
    letterSpacing: 1,
    cursor: 'pointer',
  },
  secondary: {
    padding: '4px 16px',
    background: ivory,
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    fontSize: 17,
    cursor: 'pointer',
  },
  error: {
    marginTop: 14,
  },
};
