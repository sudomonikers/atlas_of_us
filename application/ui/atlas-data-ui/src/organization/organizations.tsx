import { useEffect, useState, type FormEvent } from 'react';
import { useSession } from '../api';
import Login from '../login';
import { navigate } from '../router';
import { askForAccount, day, getOrganizations, type Organization } from './api';

const STATUS: Record<Organization['status'], string> = {
  pending: 'Waiting for approval',
  verified: 'Approved',
  declined: 'Declined',
};

//the data API's front page: what it is, the organizations the logged in person belongs to, and asking for an account
export default function Organizations() {
  const session = useSession();

  return (
    <div className="page">
      <section className="intro">
        <h1>Data API</h1>
        <p className="lead">
          The Atlas's occupations, skills, topics and abilities, and statistics about the people in it, for your own code
          and agents, over a REST API and MCP. Statistics are counts over groups of at least 20 people, rounded to the
          nearest 5, so no one can be picked out. Calls are billed monthly, with a free allowance each month.
        </p>
      </section>

      {session.status === 'authenticated' && <Mine />}
      {session.status === 'anonymous' && (
        <Login
          title="Log in to use the data API"
          lead="Use your Atlas Of Us account. You ask for your organization's account, set up billing and make keys with it."
        />
      )}
    </div>
  );
}

function Mine() {
  const [organizations, setOrganizations] = useState<Organization[]>();
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    getOrganizations().then(setOrganizations, (e: Error) => setError(e.message));
  }, []);

  const ask = (e: FormEvent) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    setError('');
    askForAccount(name.trim())
      .then((asked) => {
        setOrganizations((current) => [asked, ...(current ?? []).filter((o) => o.id !== asked.id)]);
        setName('');
      })
      .catch((e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };

  return (
    <>
      {organizations && organizations.length > 0 && (
        <section className="section">
          <div className="section-head">
            <h2>Your organizations</h2>
          </div>
          <ul className="org-list">
            {organizations.map((o) => (
              <li key={o.id}>
                <a
                  className="card org-row"
                  href={`/organization/${o.id}`}
                  onClick={(e) => {
                    e.preventDefault();
                    navigate(`/organization/${o.id}`);
                  }}
                >
                  <strong>{o.name}</strong>
                  <span className={`org-status org-status-${o.status}`}>{STATUS[o.status]}</span>
                  <span className="muted small">
                    {o.role === 'owner' ? 'Owner' : 'Member'}
                    {o.requested_at && ` · asked ${day(o.requested_at)}`}
                  </span>
                </a>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section className="section">
        <div className="section-head">
          <h2>Ask for an account</h2>
          <p className="muted">
            We check each organization before it's approved, usually within a day or two. Once it is, you set up billing
            and make keys here.
          </p>
        </div>
        <form className="card org-ask" onSubmit={ask}>
          <label className="field">
            Your organization's name
            <input value={name} onChange={(e) => setName(e.target.value)} maxLength={100} placeholder="Northwind Analytics" />
          </label>
          <button className="button" disabled={!name.trim() || busy}>
            {busy ? 'Asking' : 'Ask for an account'}
          </button>
        </form>
        {error && <p className="error">{error}</p>}
      </section>
    </>
  );
}
