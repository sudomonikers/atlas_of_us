import { useEffect, useState, type CSSProperties } from 'react';
import { getCharacteristics, type Characteristic } from './api';
import { CharacteristicChoice } from './choice';
import { RequireLogin } from '../auth/require-login';
import { navigate, replace, useSearch } from '../router';
import { AtlasError } from '../shared_components/atlas-error';
import { Mascot } from '../shared_components/mascot';
import { Nav } from '../shared_components/nav';
import { Thinking } from '../shared_components/thinking';
import { ViewTabs } from '../shared_components/view_tabs';
import { blue, brownRed, comic, gunmetal, ivory } from '../shared_components/palette';
import { failure } from '../shared_components/use_save';

//the page's views: the user's own answers, and a guide to what each characteristic is
type View = 'yours' | 'explore';
const VIEWS: { id: View; label: string; to: string; says: string }[] = [
  {
    id: 'yours',
    label: 'Yours',
    to: '/characteristics',
    says: "These are the facts about you that are one of a few choices, like which hand you use. Answer the ones you know, skip any you'd rather not, and change them whenever you like.",
  },
  {
    id: 'explore',
    label: 'Explore',
    to: '/characteristics?view=explore',
    says: "Here's what each characteristic is, the choices it has, and what I do with your answer.",
  },
];

//where in the Atlas an answer is put to use, by the characteristic's name, with the page it's used on
const USED_IN: Record<string, { what: string; to: string; page: string }> = {
  Sex: { what: 'Decides who your readings are compared with.', to: '/abilities?view=results', page: 'Abilities' },
  Handedness: { what: 'Names your hand in the steps of the tests done with one.', to: '/abilities', page: 'Abilities' },
};

//Characteristics: the user's answers on one view, and what each characteristic is on the other. ?view picks the view
function Characteristics() {
  const params = new URLSearchParams(useSearch());
  const view: View = VIEWS.find((v) => v.id === params.get('view'))?.id ?? 'yours';
  const [characteristics, setCharacteristics] = useState<Characteristic[]>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    getCharacteristics().then(
      (data) => setCharacteristics(data.characteristics),
      (e) => setError(failure(e)),
    );
  }, []);

  return (
    <RequireLogin reason="Your characteristics are yours alone, so I need to know who you are first. Make an account and let's fill them in.">
      <div style={styles.page} className="comic-page">
        <Nav />
        <header style={styles.header}>
          <h1 style={styles.title} className="comic-title">
            Characteristics
          </h1>
          <div style={styles.guide}>
            <Mascot />
            <div key={view} style={styles.bubble} className="comic-bubble comic-pop">
              {VIEWS.find((v) => v.id === view)!.says}
            </div>
          </div>
        </header>
        <ViewTabs views={VIEWS} current={view} onChoose={(v) => replace(VIEWS.find((x) => x.id === v)!.to)} />
        {error ? (
          <AtlasError message={error} />
        ) : !characteristics ? (
          <Thinking label="Looking you over" />
        ) : view === 'explore' ? (
          <Explore characteristics={characteristics} />
        ) : (
          <Yours characteristics={characteristics} onSaved={setCharacteristics} />
        )}
      </div>
    </RequireLogin>
  );
}

//every characteristic as a card, with Atlas's question and the choices to answer it with, and how everyone in the Atlas
//answered it when they compare
function Yours({ characteristics, onSaved }: { characteristics: Characteristic[]; onSaved: (characteristics: Characteristic[]) => void }) {
  const answered = characteristics.filter((c) => c.value).length;
  const [compare, setCompare] = useState(false);
  return (
    <>
      <section style={styles.intro} className="comic-panel comic-pop">
        <span className="comic-stamp" style={{ ...styles.stamp, color: blue }}>
          {answered} of {characteristics.length} answered
        </span>
        <p style={styles.introText}>
          Some things about you aren't a number to measure or a skill to learn: they're one of a few choices, and they rarely
          change. Your answers show on your profile, and a couple of them help the rest of the Atlas fit you better.
        </p>
      </section>
      <div style={styles.compare}>
        <button className="comic-chip comic-lift" style={styles.compareButton} aria-pressed={compare} onClick={() => setCompare((c) => !c)}>
          {compare ? '✓ ' : ''}Compare with everyone
        </button>
        {compare && (
          <span style={styles.compareKey}>
            <span style={styles.compareSwatch} /> how everyone in the Atlas answered, with your answer in red
          </span>
        )}
      </div>
      <ol style={styles.cards}>
        {characteristics.map((c, i) => (
          <li key={c.id} style={{ ...styles.card, '--tilt': `${[-0.6, 0.5, -0.3, 0.7][i % 4]}deg` } as CSSProperties}>
            <h2 style={styles.cardTitle}>{c.name}</h2>
            <p style={styles.question}>{c.question}</p>
            <CharacteristicChoice characteristic={c} onSaved={onSaved} />
            {compare && <Everyone characteristic={c} />}
          </li>
        ))}
      </ol>
    </>
  );
}

//how everyone in the Atlas answered a characteristic: the share giving each choice, as a bar, with the user's own
//answer in red
function Everyone({ characteristic: c }: { characteristic: Characteristic }) {
  const total = c.everyone.reduce((sum, n) => sum + n, 0);
  if (!total) return <p style={styles.everyoneNote}>Nobody has answered this one yet.</p>;
  return (
    <div style={styles.everyone}>
      <ul style={styles.shares} aria-label={`How everyone answered ${c.name.toLowerCase()}`}>
        {c.choices.map((choice, i) => {
          const share = Math.round((c.everyone[i] / total) * 100);
          const yours = choice === c.value;
          return (
            <li key={choice} style={styles.share}>
              <span style={{ ...styles.shareName, ...(yours ? { color: brownRed } : {}) }}>
                {choice}
                {yours && ' · you'}
              </span>
              <span style={styles.shareTrack}>
                <span style={{ ...styles.shareFill, width: `${share}%`, background: yours ? brownRed : blue }} />
              </span>
              <span style={styles.sharePercent}>{share}%</span>
            </li>
          );
        })}
      </ul>
      <p style={styles.everyoneNote}>
        Of the {total} {total === 1 ? 'person' : 'people'} who've answered.
      </p>
    </div>
  );
}

//what each characteristic is, the choices it has, what the user said, and where in the Atlas the answer is used
function Explore({ characteristics }: { characteristics: Characteristic[] }) {
  return (
    <ol style={styles.guideList}>
      {characteristics.map((c) => {
        const used = USED_IN[c.name];
        return (
          <li key={c.id} style={styles.entry} className="comic-panel">
            <h2 style={styles.cardTitle}>{c.name}</h2>
            <p style={styles.description}>{c.description}</p>
            <ul style={styles.chips} aria-label={`The choices for ${c.name.toLowerCase()}`}>
              {c.choices.map((choice) => (
                <li key={choice} className="comic-chip" style={choice === c.value ? styles.yourChip : undefined}>
                  {choice}
                  {choice === c.value && ' · you'}
                </li>
              ))}
            </ul>
            <p style={styles.used}>
              {used ? (
                <>
                  <strong>Used in {used.page}:</strong> {used.what}{' '}
                  <button className="comic-lift" style={styles.link} onClick={() => navigate(used.to)}>
                    Go to {used.page} ▶
                  </button>
                </>
              ) : (
                'Kept as part of your own record.'
              )}
            </p>
          </li>
        );
      })}
    </ol>
  );
}

const styles: Record<string, CSSProperties> = {
  page: {
    position: 'fixed',
    inset: 0,
    overflowY: 'auto',
    padding: '32px 24px 64px',
    boxSizing: 'border-box',
    textAlign: 'left',
  },
  //title on the left with the guide beside it; the guide drops underneath on narrow screens
  header: {
    maxWidth: 1100,
    margin: '8px auto 32px',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '16px 40px',
  },
  title: {
    fontSize: 'clamp(48px, 8vw, 84px)',
  },
  guide: {
    flex: '1 1 360px',
    display: 'flex',
    alignItems: 'center',
    gap: 16,
  },
  bubble: {
    maxWidth: 520,
    '--tilt': '-1deg',
  } as CSSProperties,
  intro: {
    maxWidth: 1100,
    margin: '0 auto 32px',
    padding: '22px clamp(16px, 4vw, 30px)',
    boxSizing: 'border-box',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '12px 28px',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': 'var(--pale-blue)',
    '--tilt': '-0.3deg',
  } as CSSProperties,
  stamp: {
    fontSize: 16,
  },
  introText: {
    flex: '1 1 320px',
    margin: 0,
    fontSize: 18,
    lineHeight: 1.4,
  },
  cards: {
    maxWidth: 1100,
    margin: '0 auto 36px',
    padding: 0,
    listStyle: 'none',
    display: 'grid',
    gridTemplateColumns: 'repeat(auto-fill, minmax(min(100%, 340px), 1fr))',
    gap: 22,
  },
  card: {
    display: 'flex',
    flexDirection: 'column',
    gap: 12,
    padding: '18px 20px',
    background: '#fff',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `4px 5px 0 ${gunmetal}`,
    transform: 'rotate(var(--tilt))',
  },
  compare: {
    maxWidth: 1100,
    margin: '0 auto 24px',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '6px 16px',
  },
  compareButton: {
    color: gunmetal,
    fontFamily: 'inherit',
    fontSize: 16,
    cursor: 'pointer',
  },
  compareKey: {
    display: 'flex',
    alignItems: 'center',
    gap: 8,
    fontSize: 16,
    fontStyle: 'italic',
    opacity: 0.8,
  },
  compareSwatch: {
    width: 22,
    height: 10,
    background: brownRed,
    border: `2px solid ${gunmetal}`,
    borderRadius: 4,
  },
  //how everyone answered, under the choices
  everyone: {
    display: 'flex',
    flexDirection: 'column',
    gap: 6,
    paddingTop: 12,
    borderTop: `3px dashed ${gunmetal}`,
  },
  shares: {
    margin: 0,
    padding: 0,
    listStyle: 'none',
    display: 'flex',
    flexDirection: 'column',
    gap: 6,
  },
  share: {
    display: 'grid',
    gridTemplateColumns: 'minmax(90px, auto) 1fr 40px',
    alignItems: 'center',
    gap: 10,
    fontSize: 15,
  },
  shareName: {
    whiteSpace: 'nowrap',
  },
  shareTrack: {
    height: 12,
    background: ivory,
    border: `2px solid ${gunmetal}`,
    borderRadius: 999,
    overflow: 'hidden',
  },
  shareFill: {
    display: 'block',
    height: '100%',
  },
  sharePercent: {
    textAlign: 'right',
    fontFamily: comic,
    fontSize: 16,
  },
  everyoneNote: {
    margin: 0,
    fontSize: 14,
    fontStyle: 'italic',
    opacity: 0.8,
  },
  cardTitle: {
    margin: 0,
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 30,
    letterSpacing: 1,
    color: brownRed,
  },
  question: {
    margin: 0,
    fontSize: 17,
    lineHeight: 1.4,
  },
  guideList: {
    maxWidth: 900,
    margin: '0 auto 36px',
    padding: 0,
    listStyle: 'none',
    display: 'flex',
    flexDirection: 'column',
    gap: 26,
  },
  entry: {
    display: 'flex',
    flexDirection: 'column',
    gap: 12,
    padding: '20px 24px',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    '--panel-fill': 'var(--pale-cinnamon)',
  } as CSSProperties,
  description: {
    margin: 0,
    fontSize: 18,
    lineHeight: 1.45,
  },
  chips: {
    margin: 0,
    padding: 0,
    listStyle: 'none',
    display: 'flex',
    flexWrap: 'wrap',
    gap: 8,
  },
  yourChip: {
    background: brownRed,
    color: ivory,
  },
  used: {
    margin: 0,
    paddingTop: 12,
    borderTop: `3px dashed ${gunmetal}`,
    fontSize: 16,
    lineHeight: 1.5,
  },
  link: {
    marginLeft: 4,
    padding: '0 12px',
    background: ivory,
    color: gunmetal,
    border: `2px solid ${gunmetal}`,
    borderRadius: 999,
    fontFamily: comic,
    fontSize: 16,
    letterSpacing: 0.5,
    cursor: 'pointer',
  },
};

export default Characteristics;
