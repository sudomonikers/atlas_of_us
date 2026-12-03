import { useEffect, useState, type CSSProperties } from 'react';
import { RequireLogin } from '../auth/require-login';
import { replace, useSearch } from '../router';
import { AtlasError } from '../shared_components/atlas-error';
import { Mascot } from '../shared_components/mascot';
import { Nav } from '../shared_components/nav';
import { Thinking } from '../shared_components/thinking';
import { ViewTabs } from '../shared_components/view_tabs';
import { addPerson, getNetwork, getPeopleOf, sentence, type Network } from './api';
import { ContactsImport } from './contacts_import';
import { NetworkGraph } from './network_graph';
import { PersonPanel } from './person_panel';
import { styles as shared } from './styles';

type View = 'map' | 'people' | 'import';
const VIEWS: { id: View; label: string }[] = [
  { id: 'map', label: 'Map' },
  { id: 'people', label: 'People' },
  { id: 'import', label: 'Import' },
];

//Your People: the friends, family and people you work with, as a map and a list, added by hand or from an export of
//your contacts. With a username, someone else's people, to look at, when their profile is public
export default function Social({ username }: { username?: string }) {
  return (
    <RequireLogin reason="I need to know who you are before I can show you anyone's people. Make an account and let's start.">
      <div style={styles.page} className="comic-page">
        <Nav />
        {username ? (
          <People key={username} username={username} />
        ) : (
          <>
            <header style={styles.header}>
              <h1 style={styles.title} className="comic-title">Your People</h1>
              <div style={styles.guide}>
                <Mascot />
                <div style={styles.bubble} className="comic-bubble comic-pop">
                  Who's in your life? Friends, family, the people you work with. Bring them in from LinkedIn or your phone, or add them one by one.
                </div>
              </div>
            </header>
            <People />
          </>
        )}
      </div>
    </RequireLogin>
  );
}

function People({ username }: { username?: string }) {
  const search = new URLSearchParams(useSearch());
  const views = username ? VIEWS.filter((v) => v.id !== 'import') : VIEWS;
  const view = (views.find((v) => v.id === search.get('view'))?.id ?? 'map') as View;
  const [network, setNetwork] = useState<Network>();
  const [error, setError] = useState<string>();
  const [selected, setSelected] = useState<string>();

  const load = () => (username ? getPeopleOf(username) : getNetwork()).then(setNetwork, (e: Error) => setError(e.message));
  useEffect(() => {
    load();
  }, []);
  const base = username ? `/people/${encodeURIComponent(username)}` : '/people';
  const show = (v: View) => replace(v === 'map' ? base : `${base}?view=${v}`);

  if (error && !network) return <AtlasError message={error} />;
  if (!network) return <Thinking label={username ? 'Finding their people' : 'Finding your people'} />;

  const panel = selected && <PersonPanel network={network} id={selected} readOnly={!!username} onChange={setNetwork} onSelect={setSelected} />;
  return (
    <>
      {username && (
        <header style={styles.header}>
          <h1 style={styles.title} className="comic-title">{network.name ? `${network.name}'s People` : 'Their People'}</h1>
        </header>
      )}
      <ViewTabs views={views} current={view} onChoose={show} />
      {view === 'import' && (
        <div style={styles.wide}>
          <ContactsImport onImported={() => { load(); show('map'); }} />
        </div>
      )}
      {view === 'map' && (
        <div style={styles.split}>
          <div style={styles.board}>
            {network.people.length === 0 ? (
              <section className="comic-panel" style={shared.panel}>
                {username ? (
                  <p style={shared.text}>Nobody here yet.</p>
                ) : (
                  <>
                    <p style={shared.text}>Nobody here yet. Import your contacts or add someone, and they'll show up around you.</p>
                    <div style={shared.row}>
                      <button className="comic-lift" style={shared.primary} onClick={() => show('import')}>Import contacts</button>
                      <button className="comic-lift" style={shared.secondary} onClick={() => show('people')}>Add someone</button>
                    </div>
                  </>
                )}
              </section>
            ) : (
              <NetworkGraph network={network} selected={selected} onSelect={setSelected} />
            )}
          </div>
          {panel && <div style={styles.side}>{panel}</div>}
        </div>
      )}
      {view === 'people' && (
        <div style={styles.split}>
          <div style={{ ...styles.side, flex: '1 1 380px', maxWidth: 'none' }}>
            <PeopleList network={network} readOnly={!!username} selected={selected} onSelect={setSelected} onChange={setNetwork} />
          </div>
          {panel && <div style={styles.side}>{panel}</div>}
        </div>
      )}
    </>
  );
}

const PAGE = 200;

function PeopleList({ network, readOnly, selected, onSelect, onChange }: { network: Network; readOnly: boolean; selected?: string; onSelect: (id: string) => void; onChange: (n: Network) => void }) {
  const [query, setQuery] = useState('');
  const [shown, setShown] = useState(PAGE);
  const names = new Map([[network.me, readOnly ? network.name : 'You'], ...network.people.map((p): [string, string] => [p.id, p.name])]);
  const q = query.trim().toLowerCase();
  const listed = network.people.filter((p) => !q || p.name.toLowerCase().includes(q) || p.emails.some((e) => e.includes(q)));
  return (
    <div style={{ ...shared.column, gap: 16 }}>
      {!readOnly && <AddSomeone onAdded={(n, id) => { onChange(n); onSelect(id); }} />}
      <section className="comic-panel" style={shared.panel}>
        <div style={{ ...shared.row, justifyContent: 'space-between' }}>
          <h2 style={shared.heading}>Everyone · {network.people.length}</h2>
          <button style={shared.link} onClick={() => onSelect(network.me)}>{readOnly ? 'Where they work' : 'Where you work'}</button>
        </div>
        <input style={shared.input} value={query} placeholder="Find someone…" onChange={(e) => { setQuery(e.target.value); setShown(PAGE); }} />
        <ul style={shared.list}>
          {listed.slice(0, shown).map((p) => {
            const mine = network.relationships.filter((r) => (r.from === network.me && r.to === p.id) || (r.to === network.me && r.from === p.id));
            return (
              <li key={p.id} style={{ ...styles.person, ...(p.id === selected ? styles.picked : {}) }}>
                <button style={shared.link} onClick={() => onSelect(p.id)}>{p.name}</button>{' '}
                <span style={shared.small}>{mine.length ? mine.map((r) => sentence(r, network.me, names).replace(`${p.name} is `, '')).join(', ') : 'not sorted yet'}</span>
              </li>
            );
          })}
        </ul>
        {listed.length > shown && <button style={shared.link} onClick={() => setShown((s) => s + PAGE)}>show more</button>}
      </section>
    </div>
  );
}

function AddSomeone({ onAdded }: { onAdded: (network: Network, id: string) => void }) {
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [phone, setPhone] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const add = () => {
    setBusy(true);
    setError(undefined);
    addPerson({ name, emails: email.trim() ? [email] : [], phones: phone.trim() ? [phone] : [], linkedin: null, note: null })
      .then((n) => {
        onAdded(n, n.id);
        setName('');
        setEmail('');
        setPhone('');
      }, (e: Error) => setError(e.message))
      .finally(() => setBusy(false));
  };
  return (
    <section className="comic-panel" style={shared.panel}>
      <h2 style={shared.heading}>Add someone</h2>
      <div style={shared.row}>
        <input style={{ ...shared.input, flex: '2 1 160px' }} value={name} placeholder="Name" onChange={(e) => setName(e.target.value)} />
        <input style={{ ...shared.input, flex: '2 1 160px' }} value={email} placeholder="Email (optional)" onChange={(e) => setEmail(e.target.value)} />
        <input style={{ ...shared.input, flex: '1 1 130px' }} value={phone} placeholder="Phone (optional)" onChange={(e) => setPhone(e.target.value)} />
        <button className="comic-lift" style={shared.primary} disabled={busy || !name.trim()} onClick={add}>Add</button>
      </div>
      <p style={shared.small}>An email or phone lets me tell when they're someone already on the Atlas.</p>
      {error && <AtlasError message={error} size={36} />}
    </section>
  );
}

const styles: Record<string, CSSProperties> = {
  page: { position: 'fixed', inset: 0, overflowY: 'auto', padding: '32px 16px 64px', boxSizing: 'border-box' },
  header: { maxWidth: 820, margin: '0 auto 24px', display: 'flex', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'center', gap: 16 },
  title: { margin: '8px 0', fontSize: 'clamp(48px, 9vw, 96px)', textAlign: 'center' },
  guide: { display: 'flex', alignItems: 'center', gap: 12, maxWidth: 420 },
  bubble: { fontSize: 17, lineHeight: 1.4 },
  narrow: { maxWidth: 820, margin: '0 auto' },
  wide: { maxWidth: 'max(80vw, 820px)', margin: '0 auto' }, //the import's review, with its pools beside the people
  split: { maxWidth: 1400, margin: '0 auto', display: 'flex', flexWrap: 'wrap', gap: 20, alignItems: 'flex-start' },
  board: { flex: '3 1 520px', height: 'min(75vh, 820px)', minWidth: 0 },
  side: { flex: '1 1 340px', maxWidth: 520, minWidth: 0 },
  person: { padding: '4px 8px', borderRadius: 10 },
  picked: { background: 'var(--pale-cinnamon)' },
};
