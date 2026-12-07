import { useEffect, useState, type CSSProperties, type MouseEvent } from 'react';
import { setPublic, useSession } from '../auth/api';
import { DOMAINS, type PersonPersonality } from '../personality/api';
import { PersonalityReport } from '../personality/report';
import { SummaryText } from '../abilities/summary';
import { capitalized, CATEGORIES } from '../abilities/api';
import { hex, standingColor } from '../abilities/body_parts';
import { LEVEL_NAMES, monthYear, type AchievedSkill } from '../skills/api';
import { BLOOM_NAMES, type EngagedTopic } from '../topics/api';
import { EvidenceList } from '../shared_components/evidence';
import { LevelSteps } from '../shared_components/level_steps';
import { navigate, replace, useSearch } from '../router';
import { Nav } from '../shared_components/nav';
import { Toggle } from '../shared_components/toggle';
import { AtlasError } from '../shared_components/atlas-error';
import { getProfile, type Achievement, type Profile as ProfileData, type ConditionOrImpairment, type ProfileAbilities } from './api';
import { Dots } from '../shared_components/thinking';
import { OverallSection } from './overall';
import { PhotosSection } from './photos';

const gunmetal = 'var(--gunmetal-black)';
const blue = 'var(--air-force-blue)';
const comic = 'var(--font-comic)';

//the Overall view, then one tab per part of the Atlas a profile shows, in the nav's order, then their achievements, then
//their photos. The open one is in the url as ?tab=, so a link can open on it
export type Tab = 'overall' | 'personality' | 'abilities' | 'characteristics' | 'topics' | 'skills' | 'achievements' | 'photos';
const TABS: { id: Tab; label: string }[] = [
  { id: 'overall', label: 'Overall' },
  { id: 'characteristics', label: 'Characteristics' },
  { id: 'personality', label: 'Personality' },
  { id: 'abilities', label: 'Abilities' },
  { id: 'topics', label: 'Topics' },
  { id: 'skills', label: 'Skills' },
  { id: 'achievements', label: 'Achievements' },
  { id: 'photos', label: 'Photos' },
];

//everything we know about someone, at /u/{username}, one section per part of them. Anyone can see it once
//they've made it public, otherwise only they can
export default function Profile({ username }: { username: string }) {
  const session = useSession();
  const [profile, setProfile] = useState<ProfileData>();
  const [error, setError] = useState<string>();
  const asked = new URLSearchParams(useSearch()).get('tab');
  const setTab = (next: Tab) => replace(next === 'overall' ? window.location.pathname : `${window.location.pathname}?tab=${next}`);

  //waits for a stored login to be checked, so an owner viewing their private profile isn't turned away
  useEffect(() => {
    if (session.status === 'checking') return;
    getProfile(username).then(setProfile, (e) => setError(e instanceof Error ? e.message : String(e)));
  }, [username, session.status]);

  const mine = session.status === 'authenticated' && session.person.username === profile?.username;
  const tab = TABS.find((t) => t.id === asked)?.id ?? 'overall';
  const shared = mine ? session.person.public : false; //the session has the owner's latest toggle
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string>(); //"Copied!"
  const [failure, setFailure] = useState<string>(); //a sharing action that failed

  const run = (action: () => Promise<unknown>) => {
    setBusy(true);
    setNote(undefined);
    setFailure(undefined);
    action()
      .catch((e) => setFailure(e instanceof Error ? e.message : String(e)))
      .finally(() => setBusy(false));
  };
  //share links go through the api's /share page, so sites that don't run javascript still get a preview card
  const shareUrl = `${window.location.origin}/share/${profile?.username}`;
  //the post's text, filled in for them. Their report's headline when they have one
  const shareText = profile?.personality.report
    ? `Atlas Of Us summed up my personality: "${profile.personality.report.headline}" Find out yours:`
    : "I'm mapping my personality on Atlas Of Us, one chapter at a time. Find out yours:";
  const copy = () => run(() => navigator.clipboard.writeText(shareUrl).then(() => setNote('Copied!')));
  //the phone's share sheet, the only way onto Instagram. Closing it without sharing isn't a failure
  const shareSheet = () =>
    run(() => navigator.share({ title: 'Atlas Of Us', text: shareText, url: shareUrl }).catch((e) => {
      if (!(e instanceof DOMException && e.name === 'AbortError')) throw e;
    }));
  const url = encodeURIComponent(shareUrl);
  const text = encodeURIComponent(shareText);
  const sites = [
    //share-offsite can't take text, so this opens LinkedIn's post composer with the text and link in it instead
    { name: 'LinkedIn', href: `https://www.linkedin.com/feed/?shareActive=true&text=${encodeURIComponent(`${shareText} ${shareUrl}`)}` },
    { name: 'X', href: `https://x.com/intent/post?url=${url}&text=${text}` },
    { name: 'Reddit', href: `https://www.reddit.com/r/Atlas_Of_Us/submit?type=LINK&url=${url}&title=${text}` },
    { name: 'Facebook', href: `https://www.facebook.com/sharer/sharer.php?u=${url}` },
  ];

  return (
    <div style={styles.page} className="comic-page">
      <Nav />
      <header style={styles.header}>
        <h1 style={styles.title} className="comic-title">
          {profile ? `This Is ${profile.first_name}` : 'This Is...'}
        </h1>
        {error ? (
          <AtlasError message={error} style={styles.bubble} />
        ) : (
          <div style={styles.bubble} className="comic-bubble comic-pop">
            {profile ? `@${profile.username}` : <>Looking them up. I'm sure they're fascinating<Dots /></>}
          </div>
        )}
      </header>

      {/* the owner's sharing controls */}
      {mine && (
        <div style={styles.share}>
          <Toggle on={shared} disabled={busy} label="Public profile" onChange={(on) => run(() => setPublic(on))} />
          <span style={styles.hint}>
            {shared ? 'Anyone with the link can see this page.' : 'Only you can see this page.'}
          </span>
          {shared && (
            <div style={styles.buttons}>
              {sites.map((site) => (
                <a key={site.name} className="comic-lift" style={styles.small} href={site.href} target="_blank" rel="noopener noreferrer">
                  {site.name}
                </a>
              ))}
              {'share' in navigator && (
                <button className="comic-lift" style={styles.small} disabled={busy} onClick={shareSheet}>
                  Share…
                </button>
              )}
              <button className="comic-lift" style={styles.small} disabled={busy} onClick={copy}>
                Copy link
              </button>
            </div>
          )}
          {note && <span style={styles.note}>{note}</span>}
          {failure && <AtlasError message={failure} />}
        </div>
      )}

      {profile && (
        <>
          <div style={styles.tabs} role="tablist" aria-label="Parts of the Atlas">
            {TABS.map((t) => (
              <button
                key={t.id}
                role="tab"
                aria-selected={tab === t.id}
                className="comic-lift"
                style={{ ...styles.tab, ...(tab === t.id ? styles.tabActive : {}) }}
                onClick={() => setTab(t.id)}
              >
                {t.label}
              </button>
            ))}
          </div>
          {tab === 'overall' && <OverallSection profile={profile} mine={mine} onOpen={setTab} />}
          {tab === 'personality' && <PersonalitySection personality={profile.personality} firstName={profile.first_name} />}
          {tab === 'abilities' && <AbilitiesSection abilities={profile.abilities} firstName={profile.first_name} mine={mine} />}
          {tab === 'characteristics' && <CharacteristicsSection characteristics={profile.characteristics} firstName={profile.first_name} mine={mine} />}
          {tab === 'topics' && <TopicsSection topics={profile.topics} firstName={profile.first_name} />}
          {tab === 'skills' && <SkillsSection skills={profile.skills} firstName={profile.first_name} />}
          {tab === 'achievements' && <AchievementsSection achievements={profile.achievements} firstName={profile.first_name} mine={mine} />}
          {tab === 'photos' && <PhotosSection initial={profile.photos} firstName={profile.first_name} mine={mine} />}
        </>
      )}

      <div style={styles.footer}>
        <button className="comic-lift" style={styles.button} onClick={() => navigate(mine ? '/personality' : '/')}>
          {mine ? 'Back to the Atlas ▶' : 'Map yourself ▶'}
        </button>
      </div>
    </div>
  );
}

//their report once they've finished every scenario, then measured traits only, grouped by domain like My Personality
function PersonalitySection({ personality, firstName }: { personality: PersonPersonality; firstName: string }) {
  const domains = DOMAINS.map((d) => ({ ...d, traits: personality.traits.filter((t) => t.domain === d.key) })).filter((d) => d.traits.length);

  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {personality.report && <PersonalityReport report={personality.report} />}
      {!domains.length && <p>{firstName} hasn't played enough chapters to be measured yet.</p>}
      {domains.map((domain) => (
        <div key={domain.key} style={styles.domain}>
          <h3 style={styles.domainTitle}>{domain.title}</h3>
          <ul style={styles.traits}>
            {domain.traits.map((t) => {
              const percent = Math.round(Math.min(Math.max(t.value, 0), 1) * 100);
              const early = t.answers < 3; //based on fewer than 3 answers, so shown faded
              return (
                <li key={t.id} style={styles.trait}>
                  <span style={styles.traitName}>
                    {t.name}
                    {early && (
                      <span className="comic-chip" title="I've only got a little to go on here, so take it with a grain of salt">
                        Early read
                      </span>
                    )}
                  </span>
                  <div style={{ ...styles.scale, ...(early ? styles.tentative : {}) }} role="meter" aria-label={t.name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
                    <div style={styles.track}>
                      <div className="comic-meter-fill" style={{ ...styles.fill, width: `${percent}%` }} />
                    </div>
                    <div style={styles.ends} aria-hidden>
                      <span>Low</span>
                      <span>High</span>
                    </div>
                  </div>
                  <span style={styles.value}>{percent}</span>
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </section>
  );
}

//Atlas's summary of everything they've added to Abilities once they've asked for one, then where they stand on each
//ability, by area like Your results, and the conditions and impairments that can affect them. The owner is pointed to
//Abilities for whatever's missing
function AbilitiesSection({ abilities, firstName, mine }: { abilities: ProfileAbilities; firstName: string; mine: boolean }) {
  const { summary, placed } = abilities;
  const areas = CATEGORIES.map((c) => ({ ...c, abilities: placed.filter((a) => a.category === c.id) })).filter((c) => c.abilities.length);
  const go = (to: string, label: string) => (
    <a style={styles.go} href={to} onClick={follow(to)}>
      {label} ▶
    </a>
  );

  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {summary && <SummaryText summary={summary} />}
      {!placed.length ? (
        mine ? (
          <p>
            You don't have a score on any ability yet. The chapters in Abilities find them out, one test at a time. {go('/abilities', 'Go to Abilities')}
          </p>
        ) : (
          <p>{firstName} hasn't taken any ability tests yet.</p>
        )
      ) : (
        !summary && mine && <p style={styles.nudge}>Once you've added a few results, I can write up what they say about you as a whole. {go('/abilities?view=results', 'Go to Your results')}</p>
      )}
      {areas.map((area) => (
        <div key={area.id} style={styles.domain}>
          <h3 style={styles.domainTitle}>{area.label}</h3>
          <ul style={styles.traits}>
            {area.abilities.map((a) => {
              const percent = Math.round(a.value * 100);
              const early = a.confidence < 0.5; //only a little to go on, so shown faded, as on Your results
              return (
                <li key={a.id} style={styles.trait}>
                  <span style={styles.traitName}>
                    {a.name}
                    {early && (
                      <span className="comic-chip" title="Only a test or two says anything about this, so take it with a grain of salt">
                        Early read
                      </span>
                    )}
                  </span>
                  <div style={{ ...styles.scale, ...(early ? styles.tentative : {}) }} role="meter" aria-label={a.name} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
                    <div style={{ ...styles.track, ...styles.line }}>
                      <span style={styles.typical} />
                      <span style={{ ...styles.dot, left: `calc(${percent}% - ${DOT / 2}px)`, background: hex(standingColor(a.value)) }} />
                    </div>
                    <div style={styles.ends} aria-hidden>
                      <span>Low</span>
                      <span>Typical</span>
                      <span>High</span>
                    </div>
                  </div>
                  <span style={styles.value}>{percent}</span>
                </li>
              );
            })}
          </ul>
        </div>
      ))}
      {abilities.conditions_and_impairments.length > 0 && (
        <div style={styles.domain}>
          <h3 style={styles.domainTitle}>Conditions and impairments</h3>
          <ul style={styles.traits}>
            {abilities.conditions_and_impairments.map((item) => (
              <li key={`${item.kind}-${item.name}`} style={styles.lived}>
                <span style={{ ...styles.traitName, flex: 'none' }}>
                  {capitalized(item.name)}
                  {notes(item) && <span className="comic-chip">{notes(item)}</span>}
                </span>
                <span style={styles.affects}>{item.affects.length ? `Can affect ${item.affects.join(', ')}.` : "Doesn't reach any of the abilities the Atlas tracks."}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {mine && (placed.length > 0 || abilities.conditions_and_impairments.length > 0) && <p style={styles.more}>{go('/abilities?view=results', 'See everything on Your results')}</p>}
    </section>
  );
}

//the characteristics they've answered, each with their answer. The owner is pointed to Characteristics for the rest
function CharacteristicsSection({ characteristics, firstName, mine }: { characteristics: ProfileData['characteristics']; firstName: string; mine: boolean }) {
  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {!characteristics.length ? (
        mine ? (
          <p>
            You haven't answered any characteristics yet, like which hand you use or your blood type.{' '}
            <a style={styles.go} href="/characteristics" onClick={follow('/characteristics')}>
              Go to Characteristics ▶
            </a>
          </p>
        ) : (
          <p>{firstName} hasn't answered any characteristics yet.</p>
        )
      ) : (
        <ul style={styles.traits}>
          {characteristics.map((c) => (
            <li key={c.name} style={styles.trait}>
              <span style={styles.traitName}>{c.name}</span>
              <span style={styles.answer}>{c.value}</span>
            </li>
          ))}
        </ul>
      )}
      {mine && characteristics.length > 0 && (
        <p style={styles.more}>
          <a style={styles.go} href="/characteristics" onClick={follow('/characteristics')}>
            Change them in Characteristics ▶
          </a>
        </p>
      )}
    </section>
  );
}

//what someone said about a condition or impairment, such as "Moderate, diagnosed, under control" or "Mild impairment"
function notes(item: ConditionOrImpairment) {
  if (item.kind === 'impairment') return item.how ? `${capitalized(item.how)} impairment` : 'Impairment';
  return [item.how && capitalized(item.how), item.diagnosed && 'diagnosed', item.managed && 'under control'].filter(Boolean).join(', ');
}

//how big an ability's dot is, in pixels
const DOT = 20;

//opens a page in the app from a link, without a reload
const follow = (to: string) => (e: MouseEvent) => {
  e.preventDefault();
  navigate(to);
};

//the topics they've placed themselves on, deepest first, each with the Bloom level they're at and their evidence
function TopicsSection({ topics, firstName }: { topics: EngagedTopic[]; firstName: string }) {
  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {!topics.length && <p>{firstName} hasn't placed themselves on any topics yet.</p>}
      {topics.map(({ topic, rank, evidence }) => {
        const to = `/topics/${encodeURIComponent(topic.id)}`;
        return (
          <div key={topic.id} style={styles.entry}>
            <div style={styles.entryHead}>
              <a style={styles.entryName} href={to} onClick={follow(to)}>
                {topic.name}
              </a>
              <span style={styles.entryLevel}>
                <LevelSteps rank={rank} total={BLOOM_NAMES.length} />
                {BLOOM_NAMES[rank - 1]}
              </span>
            </div>
            <EvidenceList evidence={evidence} />
          </div>
        );
      })}
    </section>
  );
}

//the skills they've placed themselves on, highest level first, each with the Dreyfus level they're at, since when, and
//their evidence
function SkillsSection({ skills, firstName }: { skills: AchievedSkill[]; firstName: string }) {
  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {!skills.length && <p>{firstName} hasn't placed themselves on any skills yet.</p>}
      {skills.map(({ skill, rank, achieved_on, evidence }) => {
        const to = `/skills/${encodeURIComponent(skill.id)}`;
        return (
          <div key={skill.id} style={styles.entry}>
            <div style={styles.entryHead}>
              <a style={styles.entryName} href={to} onClick={follow(to)}>
                {skill.name}
              </a>
              <span style={styles.entryLevel}>
                <LevelSteps rank={rank} total={LEVEL_NAMES.length} />
                {LEVEL_NAMES[rank - 1]}
                {achieved_on && <span style={styles.since}>since {monthYear(achieved_on)}</span>}
              </span>
            </div>
            <EvidenceList evidence={evidence} />
          </div>
        );
      })}
    </section>
  );
}

//the noteworthy things they did, the most recent first, each with when, what came of it, and the skills and topics it
//demonstrates
function AchievementsSection({ achievements, firstName, mine }: { achievements: Achievement[]; firstName: string; mine: boolean }) {
  return (
    <section style={styles.section} className="comic-panel" role="tabpanel">
      {!achievements.length &&
        (mine ? (
          <p>
            No achievements yet. Import your resume and I'll pick out your awards, certifications and results.{' '}
            <a style={styles.go} href="/resume" onClick={follow('/resume')}>
              Import my resume ▶
            </a>
          </p>
        ) : (
          <p>{firstName} hasn't added any achievements yet.</p>
        ))}
      {achievements.map((a) => (
        <div key={a.id} style={styles.entry}>
          <div style={styles.entryHead}>
            <span style={{ ...styles.entryName, color: gunmetal }}>{a.title}</span>
            {a.year !== null && <span style={styles.entryLevel}>{a.year}</span>}
          </div>
          {a.description && <p style={styles.achievementText}>{a.description}</p>}
          {a.demonstrates.length > 0 && (
            <p style={styles.demonstrates}>
              Shows{' '}
              {a.demonstrates.map((d, i) => {
                const to = `/${d.kind === 'skill' ? 'skills' : 'topics'}/${encodeURIComponent(d.id)}`;
                return (
                  <span key={d.id}>
                    {i > 0 && ', '}
                    <a style={styles.demonstrated} href={to} onClick={follow(to)}>
                      {d.name}
                    </a>
                  </span>
                );
              })}
            </p>
          )}
        </div>
      ))}
    </section>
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
  header: {
    maxWidth: 1100,
    margin: '8px auto 32px',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '16px 40px',
  },
  title: {
    fontSize: 'clamp(40px, 7vw, 76px)',
  },
  bubble: {
    maxWidth: 520,
    '--tilt': '-1deg',
  } as CSSProperties,
  share: {
    maxWidth: 1100,
    margin: '0 auto 24px',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '10px 16px',
    fontSize: 19,
  },
  hint: {
    flex: '1 1 240px',
  },
  small: {
    padding: '4px 14px',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: 'var(--font-comic)',
    fontSize: 20,
    letterSpacing: 1,
    textDecoration: 'none',
  },
  buttons: {
    display: 'flex',
    flexWrap: 'wrap',
    gap: 10,
  },
  note: {
    color: 'var(--brown-red)',
  },
  //one part of the person, as a panel. More sections will sit alongside personality
  section: {
    maxWidth: 1100,
    margin: '0 auto 32px',
    padding: '22px 28px 8px',
    boxSizing: 'border-box',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    fontSize: 19,
    '--panel-fill': 'var(--pale-blue)',
  } as CSSProperties,
  tabs: {
    maxWidth: 1100,
    margin: '0 auto 20px',
    display: 'flex',
    flexWrap: 'wrap',
    gap: 12,
  },
  tab: {
    padding: '4px 20px',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: comic,
    fontSize: 24,
    letterSpacing: 1.5,
  },
  tabActive: {
    background: 'var(--brown-red)',
    color: 'var(--ivory-white)',
  },
  domain: {
    marginBottom: 24,
  },
  domainTitle: {
    paddingBottom: 6,
    borderBottom: `4px solid ${gunmetal}`,
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 30,
    letterSpacing: 1.5,
    lineHeight: 1,
    color: 'var(--brown-red)',
  },
  entry: {
    marginBottom: 20,
    display: 'flex',
    flexDirection: 'column',
    gap: 8,
  },
  entryHead: {
    paddingBottom: 6,
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: '6px 16px',
    borderBottom: `4px solid ${gunmetal}`,
  },
  entryName: {
    fontFamily: comic,
    fontSize: 28,
    letterSpacing: 1.5,
    lineHeight: 1.1,
    color: 'var(--brown-red)',
    textDecoration: 'none',
    overflowWrap: 'anywhere',
  },
  entryLevel: {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: 10,
    fontSize: 18,
  },
  since: {
    fontSize: 15,
    color: blue,
  },
  achievementText: {
    margin: 0,
    fontSize: 17,
    lineHeight: 1.45,
  },
  demonstrates: {
    margin: 0,
    fontSize: 15,
  },
  demonstrated: {
    color: 'var(--brown-red)',
    fontWeight: 600,
  },
  traits: {
    margin: 0,
    padding: 0,
    listStyle: 'none',
  },
  //name, bar and score on one line, wrapping on narrow screens
  trait: {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '4px 24px',
    padding: '12px 0',
    borderBottom: '2px dashed rgba(57, 61, 63, 0.35)',
  },
  traitName: {
    flex: '1 1 200px',
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: 8,
    fontFamily: comic,
    fontSize: 22,
    letterSpacing: 0.5,
  },
  scale: {
    flex: '3 1 300px',
  },
  track: {
    height: 18,
    padding: 3,
    background: '#fff',
    border: `3px solid ${gunmetal}`,
    borderRadius: '12px 8px 14px 7px / 8px 14px 7px 12px',
    overflow: 'hidden',
  },
  fill: {
    height: '100%',
    background: `repeating-linear-gradient(-45deg, ${blue} 0 10px, #7d9dba 10px 20px)`,
    borderRadius: 6,
  },
  ends: {
    display: 'flex',
    justifyContent: 'space-between',
    margin: '2px 4px 0',
    fontSize: 14,
    opacity: 0.6,
  },
  tentative: {
    opacity: 0.5,
  },
  //an ability's track: a dot along it, with typical marked in the middle
  line: {
    position: 'relative',
    height: 24,
    padding: 0,
    overflow: 'visible',
  },
  typical: {
    position: 'absolute',
    left: '50%',
    top: 2,
    bottom: 2,
    borderLeft: `2px dashed rgba(57, 61, 63, 0.45)`,
  },
  dot: {
    position: 'absolute',
    top: `calc(50% - ${DOT / 2}px)`,
    width: DOT,
    height: DOT,
    boxSizing: 'border-box',
    border: `3px solid ${gunmetal}`,
    borderRadius: '50%',
  },
  go: {
    fontFamily: comic,
    fontSize: 20,
    letterSpacing: 1,
    color: 'var(--brown-red)',
    whiteSpace: 'nowrap',
  },
  more: {
    textAlign: 'right',
  },
  nudge: {
    marginBottom: 20,
  },
  //a condition or impairment: its name and what they said about it, then the abilities it can affect
  lived: {
    display: 'flex',
    flexDirection: 'column',
    gap: 4,
    padding: '12px 0',
    borderBottom: '2px dashed rgba(57, 61, 63, 0.35)',
  },
  affects: {
    fontSize: 17,
    lineHeight: 1.4,
  },
  //a characteristic's answer, beside its name
  answer: {
    fontFamily: comic,
    fontSize: 22,
    letterSpacing: 0.5,
    color: blue,
  },
  value: {
    width: 40,
    textAlign: 'right',
    fontFamily: comic,
    fontSize: 22,
    color: blue,
  },
  footer: {
    maxWidth: 1100,
    margin: '40px auto 0',
    textAlign: 'center',
  },
  button: {
    padding: '6px 18px',
    background: 'var(--air-force-blue)',
    color: 'var(--ivory-white)',
    border: `3px solid ${gunmetal}`,
    borderRadius: '14px 8px 12px 6px / 8px 12px 6px 14px',
    boxShadow: `3px 4px 0 ${gunmetal}`,
    fontFamily: 'var(--font-comic)',
    fontSize: 24,
    letterSpacing: 1.5,
  },
};
