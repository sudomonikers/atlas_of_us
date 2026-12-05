import { useEffect, useState } from 'react';
import { useSession } from '../api';
import Login from '../login';
import { day, decideOrganization, listWaitingOrganizations, type WaitingOrganization } from '../organization/api';

//organizations asking for a data API account, each approved or declined by hand, for admins. The data API checks admin
//on every call too, this keeps everyone else from seeing an empty page
export default function Approvals() {
  const session = useSession();

  if (session.status === 'anonymous') {
    return (
      <div className="page">
        <Login title="Log in to approve organizations" lead="Use your Atlas Of Us account." />
      </div>
    );
  }
  if (session.status === 'checking') return <div className="page" />;
  if (!session.person.admin) {
    return (
      <div className="page">
        <p className="notice">You don't have access to that.</p>
      </div>
    );
  }
  return <Waiting />;
}

function Waiting() {
  const [waiting, setWaiting] = useState<WaitingOrganization[]>();
  const [deciding, setDeciding] = useState<string>();
  const [error, setError] = useState('');

  useEffect(() => {
    listWaitingOrganizations().then(setWaiting, (e: Error) => setError(e.message));
  }, []);

  const decide = (o: WaitingOrganization, approve: boolean) => {
    if (!approve && !window.confirm(`Decline ${o.name}? They can ask again.`)) return;
    setDeciding(o.id);
    setError('');
    decideOrganization(o.id, approve)
      .then(() => setWaiting((list) => (list ?? []).filter((w) => w.id !== o.id)))
      .catch((e: Error) => setError(e.message))
      .finally(() => setDeciding(undefined));
  };

  return (
    <div className="page">
      <section className="intro">
        <h1>Approvals</h1>
        <p className="lead">Organizations asking for a data API account. Approved, the person who asked owns it.</p>
      </section>
      {error && <p className="error">{error}</p>}
      {waiting && waiting.length === 0 && <p className="muted">No organizations are waiting.</p>}
      {waiting && waiting.length > 0 && (
        <ul className="org-list">
          {waiting.map((o) => (
            <li key={o.id} className="card org-row org-waiting">
              <strong>{o.name}</strong>
              <span className="muted small">
                Asked by {o.owner || 'someone'}
                {o.owner_email && ` <${o.owner_email}>`}
                {o.requested_at && ` on ${day(o.requested_at)}`} · {o.worked_there} in the Atlas worked there
              </span>
              <span className="org-decide">
                <button className="button-quiet" disabled={deciding === o.id} onClick={() => decide(o, false)}>
                  Decline
                </button>
                <button className="button" disabled={deciding === o.id} onClick={() => decide(o, true)}>
                  Approve
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
