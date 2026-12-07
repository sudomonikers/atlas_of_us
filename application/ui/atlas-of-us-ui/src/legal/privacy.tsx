import type { CSSProperties, ReactNode } from 'react';
import { navigate } from '../router';
import { Nav } from '../shared_components/nav';

const gunmetal = 'var(--gunmetal-black)';
const brownRed = 'var(--brown-red)';
const comic = 'var(--font-comic)';

export const CONTACT_EMAIL = 'sudomonikers@gmail.com';
const UPDATED = 'December 6, 2026';

const Link = ({ to, children }: { to: string; children: ReactNode }) => (
  <a
    href={to}
    style={styles.link}
    onClick={(e) => {
      e.preventDefault();
      navigate(to);
    }}
  >
    {children}
  </a>
);

const Mail = () => (
  <a href={`mailto:${CONTACT_EMAIL}`} style={styles.link}>
    {CONTACT_EMAIL}
  </a>
);

const SECTIONS: { heading: string; body: ReactNode }[] = [
  {
    heading: 'Who we are',
    body: (
      <p>
        Atlas Of Us is a sole proprietorship that runs atlas-of-us.com and its sites at business.atlas-of-us.com,
        soulmates.atlas-of-us.com and data.atlas-of-us.com, which share one account. This policy covers all of them. You can
        reach us at <Mail />.
      </p>
    ),
  },
  {
    heading: 'What we collect',
    body: (
      <ul>
        <li>
          <strong>Your account:</strong> your first and last name, username, phone number, email address, birthday and
          password. Your password is kept by our sign-in provider, Amazon Cognito, and never stored by us in readable form.
        </li>
        <li>
          <strong>Your Atlas:</strong> what you tell us and what we work out from it, including your answers to personality
          scenes and the scores, traits and reports that come from them; your skills, knowledge and quiz answers; the
          abilities you measure and the body conditions you add; your work history, achievements and goals.
        </li>
        <li>
          <strong>Files you give us:</strong> resumes, evidence for your skills and achievements, and contact exports.
        </li>
        <li>
          <strong>The people you add:</strong> names, emails, phone numbers and LinkedIn addresses of people in your life,
          whether you add them one by one or import them from a contacts export, and how you know them. If someone adds you
          before you have an account, what they added is kept with your phone number or email, and becomes part of your
          account when you join, where what you set replaces it.
        </li>
        <li>
          <strong>Payments:</strong> which credits and subscriptions you've bought. Payments go through Stripe's own pages,
          so your card details are handled by Stripe and never reach us.
        </li>
        <li>
          <strong>What you send us:</strong> feedback you submit and emails you send to the atlas-of-us.com domain.
        </li>
        <li>
          <strong>Technical records:</strong> logs of the requests our servers answer, which hold the page or feature
          asked for, when, and how it went. Your session is kept in your browser's local storage so you stay signed in.
        </li>
      </ul>
    ),
  },
  {
    heading: 'How we use it',
    body: (
      <ul>
        <li>To build your Atlas and show it to you: your personality, skills, knowledge, abilities, people and the occupations that fit you.</li>
        <li>To sign you in, check your phone is yours with a one-time code, and keep your account secure.</li>
        <li>To run the features you pay for, and keep track of your credits and subscription.</li>
        <li>To send you the text messages described below, and emails about your account.</li>
        <li>To keep the service working: finding and fixing errors, and measuring how its features are used.</li>
      </ul>
    ),
  },
  {
    heading: 'AI processing',
    body: (
      <p>
        Some features use AI models, run on Amazon Bedrock in our own AWS account: scoring your personality answers,
        writing your reports and summaries, reading a resume you upload, and making sense of a contacts export. What a
        feature needs is sent to the model to produce its result. Amazon Bedrock doesn't use what it processes to train
        models.
      </p>
    ),
  },
  {
    heading: 'Text messages',
    body: (
      <>
        <p>
          We text your phone a one-time code when you create an account or reset your password. If you choose to get
          reminders, by checking the box when you create your account, we also text you occasional reminders about your
          Atlas, such as a personality chapter you haven't finished or a skill you're working on. Message frequency
          varies. Message and data rates may apply. Reply STOP to stop reminders at any time, or HELP for help.
        </p>
        <p>
          No mobile information will be shared with third parties or affiliates for marketing or promotional purposes.
          Text messaging opt-in data and consent are never shared with any third party. Your number is shared only with
          the service providers that deliver our messages. The full terms for our texts are in our{' '}
          <Link to="/terms">Terms of Service</Link>.
        </p>
      </>
    ),
  },
  {
    heading: 'Who we share it with',
    body: (
      <ul>
        <li>
          <strong>Service providers that run the Atlas for us:</strong> Amazon Web Services (hosting, storage, sign-in,
          email, text messages and AI models), Neo4j Aura (the database your Atlas lives in) and Stripe (payments). They
          handle your information only to provide their service to us.
        </li>
        <li>
          <strong>People you show your profile to:</strong> your profile is visible to others only when you make it public,
          and you can make it private again at any time.
        </li>
        <li>
          <strong>Your own agents:</strong> when you make an API key, the AI agents and apps you give it to can read your
          Atlas, until you revoke the key.
        </li>
        <li>
          <strong>Organizations, as statistics only:</strong> organizations can buy statistics about groups of people
          through our data API, such as how many people hold a skill. No one's own information is shared. A group of fewer
          than 20 people is held back, and counts are rounded, so no person can be picked out.
        </li>
        <li>
          <strong>When the law requires it:</strong> to comply with a valid legal request, or to protect the rights and
          safety of our users and others.
        </li>
      </ul>
    ),
  },
  {
    heading: 'What we never do',
    body: (
      <p>
        We don't sell your personal information, we don't show ads, and our sites run no third-party analytics or tracking
        scripts.
      </p>
    ),
  },
  {
    heading: 'Where it is kept',
    body: (
      <p>
        Your information is stored in our AWS account in the United States and in our Neo4j Aura database, and it's
        encrypted whenever it moves between them and you.
        Request logs are kept for 14 days. Everything else is kept while your account is open.
      </p>
    ),
  },
  {
    heading: 'Your choices',
    body: (
      <ul>
        <li>You can see and change what's in your Atlas at any time in the app.</li>
        <li>You can make your profile public or private, and revoke any API key you've made.</li>
        <li>You can stop reminder texts by replying STOP to any of them.</li>
        <li>
          You can ask for a copy of your information, or for your account and everything in it to be deleted, by emailing{' '}
          <Mail />. We'll do it within 30 days.
        </li>
      </ul>
    ),
  },
  {
    heading: 'Children',
    body: <p>The Atlas is for people 13 and older. We don't knowingly collect information from children under 13, and we delete it if we learn we have.</p>,
  },
  {
    heading: 'Changes to this policy',
    body: <p>When this policy changes, we'll post the new version here with its date, and tell you in the app or by email if the change is significant.</p>,
  },
];

//the privacy policy, at /privacy
export default function Privacy() {
  return (
    <div style={styles.page} className="comic-page">
      <Nav />
      <h1 style={styles.title} className="comic-title">
        Privacy Policy
      </h1>
      <article style={styles.panel} className="comic-panel">
        <p style={styles.updated}>Last updated {UPDATED}</p>
        <p>
          The Atlas of Us is a map of you, so it holds a lot about you. This policy says what we collect, what we do with it,
          who sees it, and the choices you have.
        </p>
        {SECTIONS.map(({ heading, body }) => (
          <section key={heading}>
            <h2 style={styles.heading}>{heading}</h2>
            {body}
          </section>
        ))}
      </article>
    </div>
  );
}

const styles: Record<string, CSSProperties> = {
  page: {
    position: 'fixed',
    inset: 0,
    overflowY: 'auto',
    padding: '32px 16px 64px',
    boxSizing: 'border-box',
  },
  title: {
    margin: '8px auto 36px',
    fontSize: 'clamp(40px, 8vw, 80px)',
    textAlign: 'center',
  },
  panel: {
    maxWidth: 820,
    margin: '0 auto',
    padding: '22px clamp(18px, 4vw, 40px) 28px',
    boxSizing: 'border-box',
    borderRadius: 'var(--wobbly)',
    fontSize: 18,
    lineHeight: 1.5,
    '--panel-fill': 'var(--ivory-white)',
  } as CSSProperties,
  updated: { margin: 0, fontStyle: 'italic', color: gunmetal },
  heading: {
    margin: '28px 0 8px',
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 30,
    letterSpacing: 1,
    color: brownRed,
  },
  link: { color: brownRed, fontWeight: 700 },
};
