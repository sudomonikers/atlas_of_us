import { useEffect, useState, type FormEvent } from 'react';
import { useSession } from '../api';
import Login from '../login';
import { navigate, replace, useSearch } from '../router';
import {
  DATA_API,
  confirmBilling,
  day,
  getKeys,
  getOrganizations,
  getUsage,
  makeKey,
  manageBilling,
  revokeKey,
  setUpBilling,
  type Key,
  type Organization,
  type Usage,
} from './api';

//one organization's data API account: waiting for approval, then billing, keys and usage. Stripe sends the owner back
//here with ?checkout= once billing is set up, which is settled before the page shows
export default function OrganizationPage({ id }: { id: string }) {
  const session = useSession();
  const search = useSearch();
  const [organization, setOrganization] = useState<Organization | null>();
  const [error, setError] = useState('');
  const [settling, setSettling] = useState(() => new URLSearchParams(search).has('checkout'));

  const load = () =>
    getOrganizations().then((all) => setOrganization(all.find((o) => o.id === id) ?? null), (e: Error) => setError(e.message));

  useEffect(() => {
    if (session.status !== 'authenticated') return;
    const checkout = new URLSearchParams(search).get('checkout');
    if (checkout) {
      confirmBilling(id, checkout)
        .catch((e: Error) => setError(e.message))
        .finally(() => {
          setSettling(false);
          replace(`/organization/${id}`);
          load();
        });
    } else {
      load();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, session.status]);

  if (session.status === 'anonymous') {
    return (
      <div className="page">
        <Login
          title="Log in to see your organization"
          lead="Use the Atlas Of Us account that owns or belongs to it. Its billing, keys and usage are here."
        />
      </div>
    );
  }

  return (
    <div className="page">
      <a
        className="back"
        href="/organization"
        onClick={(e) => {
          e.preventDefault();
          navigate('/organization');
        }}
      >
        Data API
      </a>
      {settling || organization === undefined ? (
        <p className="muted">{settling ? 'Checking on your billing' : 'Loading'}</p>
      ) : organization === null ? (
        <p className="muted">That organization isn't one of yours.</p>
      ) : (
        <Account organization={organization} />
      )}
      {error && <p className="error">{error}</p>}
    </div>
  );
}

function Account({ organization }: { organization: Organization }) {
  const owner = organization.role === 'owner';
  const [error, setError] = useState('');
  const go = (to: () => Promise<void>) => {
    setError('');
    to().catch((e: Error) => setError(e.message));
  };

  return (
    <>
      <section className="intro">
        <h1>{organization.name}</h1>
        {organization.status === 'pending' && (
          <p className="lead">
            Your account is waiting for approval. We check each organization first, usually within a day or two, and you
            can set up billing and make keys once it's approved.
          </p>
        )}
        {organization.status === 'declined' && (
          <p className="lead">This organization's account was declined. Reply to the email from us if you think that's wrong.</p>
        )}
      </section>

      {organization.status === 'verified' && owner && (
        <>
          <section className="section">
            <div className="section-head">
              <h2>Billing</h2>
            </div>
            <div className="card org-billing">
              {organization.billing ? (
                <>
                  <p>Billing is set up. Calls are billed at the end of each month, after the free allowance.</p>
                  <button className="button-quiet" onClick={() => go(() => manageBilling(organization.id))}>
                    Invoices and payment
                  </button>
                </>
              ) : (
                <>
                  <p>Set up billing to have your keys answered. Nothing is charged until you go past the free allowance.</p>
                  <button className="button" onClick={() => go(() => setUpBilling(organization.id))}>
                    Set up billing
                  </button>
                </>
              )}
            </div>
          </section>
          <Keys organization={organization} />
          <UsageSection id={organization.id} />
        </>
      )}
      {organization.status === 'verified' && !owner && (
        <p className="muted">Ask your organization's owner for a key.</p>
      )}
      {error && <p className="error">{error}</p>}
    </>
  );
}

function Keys({ organization }: { organization: Organization }) {
  const [keys, setKeys] = useState<Key[]>();
  const [name, setName] = useState('');
  const [made, setMade] = useState<{ id: string; key: string }>();
  const [copied, setCopied] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    getKeys(organization.id).then(setKeys, (e: Error) => setError(e.message));
  }, [organization.id]);

  const make = (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    setError('');
    makeKey(organization.id, name.trim())
      .then(({ key, api_key }) => {
        setMade({ id: api_key.id, key });
        setCopied('');
        setName('');
        setKeys((current) => [api_key, ...(current ?? [])]);
      })
      .catch((e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };

  const revoke = (key: Key) => {
    if (!window.confirm(`Revoke "${key.name}"? Anything using it stops working.`)) return;
    setError('');
    revokeKey(organization.id, key.id)
      .then(() => {
        setKeys((current) => current?.filter((k) => k.id !== key.id));
        setMade((shown) => (shown?.id === key.id ? undefined : shown));
      })
      .catch((e: Error) => setError(e.message));
  };

  const copy = (what: string, text: string) =>
    navigator.clipboard.writeText(text).then(() => setCopied(what), () => setError("We couldn't copy that. Select it and copy it yourself."));

  const example = made && `curl -H "Authorization: Bearer ${made.key}" ${DATA_API}/v1/stats/population`;

  return (
    <section className="section">
      <div className="section-head">
        <h2>Keys</h2>
        <p className="muted">
          Send a key as a bearer token to {DATA_API}/v1, or connect an agent to {DATA_API}/mcp with it.
        </p>
      </div>

      {made && (
        <div className="card org-made" role="status">
          <strong>Your new key</strong>
          <p className="muted">Copy it now. This is the only time it's shown.</p>
          <div className="org-copy">
            <code>{made.key}</code>
            <button className="button-quiet" onClick={() => copy('key', made.key)}>
              {copied === 'key' ? 'Copied' : 'Copy'}
            </button>
          </div>
          <p className="muted">Try it:</p>
          <div className="org-copy">
            <code>{example}</code>
            <button className="button-quiet" onClick={() => copy('example', example!)}>
              {copied === 'example' ? 'Copied' : 'Copy'}
            </button>
          </div>
          <button className="button-quiet" onClick={() => setMade(undefined)}>
            I've copied it
          </button>
        </div>
      )}

      <form className="org-ask" onSubmit={make}>
        <label className="field">
          Name it for what uses it
          <input value={name} onChange={(e) => setName(e.target.value)} maxLength={60} placeholder="Analytics pipeline" aria-label="Key name" />
        </label>
        <button className="button" disabled={!name.trim() || busy}>
          {busy ? 'Making it' : 'Make a key'}
        </button>
      </form>

      {keys && keys.length > 0 && (
        <ul className="org-list">
          {keys.map((k) => (
            <li key={k.id} className="card org-key">
              <div>
                <strong>{k.name}</strong>
                <p className="muted small">
                  <code>{k.prefix}...</code> · made {day(k.created_at)} · {k.last_used_at ? `last used ${day(k.last_used_at)}` : 'not used yet'}
                </p>
              </div>
              <button className="button-quiet" onClick={() => revoke(k)}>
                Revoke
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && <p className="error">{error}</p>}
    </section>
  );
}

function UsageSection({ id }: { id: string }) {
  const [usage, setUsage] = useState<Usage>();
  const [error, setError] = useState('');

  useEffect(() => {
    getUsage(id).then(setUsage, (e: Error) => setError(e.message));
  }, [id]);

  const most = Math.max(1, ...(usage?.days.map((d) => d.calls) ?? []));

  return (
    <section className="section">
      <div className="section-head">
        <h2>Usage</h2>
        <p className="muted">Calls as we count them. Stripe receives them within the hour.</p>
      </div>
      {usage && (
        <div className="card">
          <p>
            <strong>{usage.this_month.toLocaleString('en-US')}</strong> calls this month
          </p>
          {usage.days.length > 0 ? (
            <ul className="org-days" aria-label="Calls each day, the last 30 days">
              {usage.days.map((d) => (
                <li key={d.day}>
                  <span className="small muted">{new Date(`${d.day}T00:00:00Z`).toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' })}</span>
                  <span className="org-bar">
                    <span style={{ width: `${(d.calls / most) * 100}%` }} />
                  </span>
                  <span className="small">{d.calls.toLocaleString('en-US')}</span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="muted">No calls in the last 30 days.</p>
          )}
        </div>
      )}
      {error && <p className="error">{error}</p>}
    </section>
  );
}
