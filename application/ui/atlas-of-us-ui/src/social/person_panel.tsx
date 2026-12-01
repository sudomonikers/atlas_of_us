import { useState } from 'react';
import { navigate } from '../router';
import { AtlasError } from '../shared_components/atlas-error';
import {
  editPerson, KINDS, removeJob, sentence, removePerson, removeRelationship, setJob, setRelationship, TYPE_NAMES,
  type Contact, type LinkType, type Network,
} from './api';
import { styles } from './styles';

interface PanelProps {
  network: Network;
  id: string; //who it's about: you, or one of your people
  readOnly: boolean; //someone else's people, to look at
  onChange: (network: Network) => void;
  onSelect: (id: string | undefined) => void;
}

//one person: their card, the links drawn to them, and where they work. For whose people they are, only where they work
export function PersonPanel({ network, id, readOnly, onChange, onSelect }: PanelProps) {
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const me = id === network.me;
  const person = network.people.find((p) => p.id === id);
  const owner = readOnly ? network.name || 'They' : 'You';
  const names = new Map([[network.me, owner], ...network.people.map((p): [string, string] => [p.id, p.name])]);

  const run = (call: () => Promise<Network>) => {
    setBusy(true);
    setError(undefined);
    call().then(onChange, (e: Error) => setError(e.message)).finally(() => setBusy(false));
  };

  if (!me && !person) return null;
  const links = network.relationships.filter((r) => r.from === id || r.to === id);
  const jobs = network.jobs.filter((j) => j.person === id);

  return (
    <section className="comic-panel" style={styles.panel} aria-label={me ? owner : person!.name}>
      <div style={{ ...styles.row, justifyContent: 'space-between' }}>
        <h2 style={styles.heading}>{me ? owner : person!.name}</h2>
        <button style={styles.remove} aria-label="Close" onClick={() => onSelect(undefined)}>×</button>
      </div>
      {person && (readOnly
        ? <CardView person={person} />
        : <CardEditor key={person.id} person={person} busy={busy} onSave={(card) => run(() => editPerson(person.id, card))} />)}

      {!me && (
        <div style={styles.column}>
          <h3 style={styles.subheading}>{readOnly ? 'How they know each other' : 'How you know them'}</h3>
          {links.length === 0 && <p style={styles.small}>No links yet.</p>}
          <ul style={styles.list}>
            {links.map((r) => (
              <li key={r.id} style={styles.row}>
                <span>{sentence(r, names)}</span>
                {r.since && <span style={styles.small}>since {r.since}</span>}
                {r.closeness && <span style={styles.small}>closeness {r.closeness}/5</span>}
                {r.from !== network.me && r.from !== id && (
                  <button style={styles.link} onClick={() => onSelect(r.from)}>see {names.get(r.from)}</button>
                )}
                {r.to !== network.me && r.to !== id && (
                  <button style={styles.link} onClick={() => onSelect(r.to)}>see {names.get(r.to)}</button>
                )}
                {!readOnly && <button style={styles.remove} disabled={busy} aria-label="Remove this link" onClick={() => run(() => removeRelationship(r.id))}>×</button>}
              </li>
            ))}
          </ul>
          {!readOnly && <LinkForm network={network} id={id} busy={busy} onAdd={(link) => run(() => setRelationship(link))} />}
        </div>
      )}

      <div style={styles.column}>
        <h3 style={styles.subheading}>{me && !readOnly ? 'Where you work' : 'Where they work'}</h3>
        <ul style={styles.list}>
          {jobs.map((j) => (
            <li key={j.id} style={styles.row}>
              <span>{j.title ? `${j.title} at ${j.organization}` : j.organization}</span>
              {(j.from || j.to) && <span style={styles.small}>{j.from ?? '?'} – {j.to ?? 'now'}</span>}
              {!readOnly && <button style={styles.remove} disabled={busy} aria-label="Remove this job" onClick={() => run(() => removeJob(j.id))}>×</button>}
            </li>
          ))}
        </ul>
        {jobs.length === 0 && readOnly && <p style={styles.small}>None recorded.</p>}
        {!readOnly && <JobForm busy={busy} onAdd={(work) => run(() => setJob({ ...work, person: id }))} />}
      </div>

      {person?.username && (
        <div style={styles.row}>
          <button style={styles.link} onClick={() => navigate(`/u/${person.username}`)}>
            {person.name} is on the Atlas: see their profile
          </button>
          <button style={styles.link} onClick={() => navigate(`/people/${person.username}`)}>see their people</button>
        </div>
      )}
      {person && !readOnly && (
        <div>
          <button
            className="comic-lift"
            style={styles.secondary}
            disabled={busy}
            onClick={() => window.confirm(`Take ${person.name} out of your people, with every link you drew to them?`) && run(() => removePerson(person.id).then((n) => (onSelect(undefined), n)))}
          >
            Remove from my people
          </button>
        </div>
      )}
      {error && <AtlasError message={error} size={36} />}
    </section>
  );
}

const split = (s: string) => s.split(',').map((x) => x.trim()).filter(Boolean);

//what's known about one of someone else's people
function CardView({ person }: { person: Contact }) {
  const reach = [...person.emails, ...person.phones];
  return (
    <div style={styles.column}>
      {reach.length > 0 && <p style={styles.small}>{reach.join(' · ')}</p>}
      {person.linkedin && <a style={styles.small} href={person.linkedin} target="_blank" rel="noreferrer">{person.linkedin}</a>}
      {person.note && <p style={styles.small}>{person.note}</p>}
    </div>
  );
}

//a stub's name, emails, phones and profile are shared by everyone who has them in their people, and an account sets its
//own, so for one only the note is yours to change
function CardEditor({ person, busy, onSave }: { person: Contact; busy: boolean; onSave: (card: { name: string; emails: string[]; phones: string[]; linkedin: string | null; note: string | null }) => void }) {
  const [name, setName] = useState(person.name);
  const [emails, setEmails] = useState(person.emails.join(', '));
  const [phones, setPhones] = useState(person.phones.join(', '));
  const [linkedin, setLinkedin] = useState(person.linkedin ?? '');
  const [note, setNote] = useState(person.note ?? '');
  const changed = name !== person.name || emails !== person.emails.join(', ') || phones !== person.phones.join(', ')
    || linkedin !== (person.linkedin ?? '') || note !== (person.note ?? '');
  return (
    <div style={styles.column}>
      {!person.account && (
        <>
          <div style={styles.row}>
            <label style={styles.label}>Name<input style={styles.input} value={name} onChange={(e) => setName(e.target.value)} /></label>
            <label style={styles.label}>Emails<input style={styles.input} value={emails} placeholder="a@b.com, c@d.com" onChange={(e) => setEmails(e.target.value)} /></label>
          </div>
          <div style={styles.row}>
            <label style={styles.label}>Phones<input style={styles.input} value={phones} placeholder="+1 555 123 4567" onChange={(e) => setPhones(e.target.value)} /></label>
            <label style={styles.label}>LinkedIn<input style={styles.input} value={linkedin} placeholder="linkedin.com/in/…" onChange={(e) => setLinkedin(e.target.value)} /></label>
          </div>
        </>
      )}
      <label style={styles.label}>Note<textarea style={{ ...styles.input, minHeight: 60 }} value={note} onChange={(e) => setNote(e.target.value)} /></label>
      {changed && (
        <div>
          <button className="comic-lift" style={styles.primary} disabled={busy}
            onClick={() => onSave({ name, emails: split(emails), phones: split(phones), linkedin: linkedin || null, note: note || null })}>
            Save
          </button>
        </div>
      )}
      <p style={styles.small}>
        {person.account
          ? `${person.name} is on the Atlas and keeps their own details. The note is yours.`
          : `Everyone who has ${person.name} in their people shares this card until they join the Atlas. The note is yours.`}
      </p>
    </div>
  );
}

//"[this person] is [whose] [kind]": a link from you or another of your people to them
function LinkForm({ network, id, busy, onAdd }: { network: Network; id: string; busy: boolean; onAdd: (link: { from: string; to: string; type: LinkType; kind: string; closeness: number | null; since: string | null }) => void }) {
  const [from, setFrom] = useState(network.me);
  const [kind, setKind] = useState('friend:friend');
  const [closeness, setCloseness] = useState('');
  const [since, setSince] = useState('');
  const [query, setQuery] = useState('');
  const others = network.people.filter((p) => p.id !== id);
  const matches = query.trim() ? others.filter((p) => p.name.toLowerCase().includes(query.trim().toLowerCase())).slice(0, 6) : [];
  const fromName = from === network.me ? 'your' : `${network.people.find((p) => p.id === from)?.name}'s`;
  return (
    <div style={{ ...styles.column, padding: '10px 0' }}>
      <div style={styles.row}>
        <span>They're {fromName}</span>
        <select style={styles.input} value={kind} onChange={(e) => setKind(e.target.value)}>
          {(Object.keys(KINDS) as LinkType[]).map((type) => (
            <optgroup key={type} label={TYPE_NAMES[type]}>
              {KINDS[type].map(([k, label]) => <option key={k} value={`${type}:${k}`}>{label}</option>)}
            </optgroup>
          ))}
        </select>
        <select style={styles.input} value={closeness} aria-label="Closeness" onChange={(e) => setCloseness(e.target.value)}>
          <option value="">closeness</option>
          {[1, 2, 3, 4, 5].map((c) => <option key={c} value={c}>{c} of 5</option>)}
        </select>
        <input style={{ ...styles.input, width: 110 }} value={since} placeholder="since yyyy" onChange={(e) => setSince(e.target.value)} />
      </div>
      <div style={styles.row}>
        {from !== network.me ? (
          <button style={styles.link} onClick={() => setFrom(network.me)}>make it yours instead</button>
        ) : (
          <>
            <input style={{ ...styles.input, flex: '1 1 180px' }} value={query} placeholder="or someone else's: find them…" onChange={(e) => setQuery(e.target.value)} />
            {matches.map((p) => (
              <button key={p.id} style={styles.link} onClick={() => { setFrom(p.id); setQuery(''); }}>{p.name}</button>
            ))}
          </>
        )}
      </div>
      <div>
        <button className="comic-lift" style={styles.primary} disabled={busy} onClick={() => {
          const [type, k] = kind.split(':') as [LinkType, string];
          onAdd({ from, to: id, type, kind: k, closeness: closeness ? Number(closeness) : null, since: since.trim() || null });
        }}>
          Add this link
        </button>
      </div>
    </div>
  );
}

function JobForm({ busy, onAdd }: { busy: boolean; onAdd: (work: { organization: string; title: string | null; from: string | null; to: string | null }) => void }) {
  const [organization, setOrganization] = useState('');
  const [title, setTitle] = useState('');
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  return (
    <div style={styles.row}>
      <input style={{ ...styles.input, flex: '2 1 160px' }} value={organization} placeholder="Organization" onChange={(e) => setOrganization(e.target.value)} />
      <input style={{ ...styles.input, flex: '2 1 140px' }} value={title} placeholder="Title" onChange={(e) => setTitle(e.target.value)} />
      <input style={{ ...styles.input, width: 90 }} value={from} placeholder="from yyyy" onChange={(e) => setFrom(e.target.value)} />
      <input style={{ ...styles.input, width: 90 }} value={to} placeholder="to yyyy" onChange={(e) => setTo(e.target.value)} />
      <button className="comic-lift" style={styles.secondary} disabled={busy || !organization.trim()} onClick={() => {
        onAdd({ organization, title: title.trim() || null, from: from.trim() || null, to: to.trim() || null });
        setOrganization('');
        setTitle('');
        setFrom('');
        setTo('');
      }}>
        Add
      </button>
    </div>
  );
}
