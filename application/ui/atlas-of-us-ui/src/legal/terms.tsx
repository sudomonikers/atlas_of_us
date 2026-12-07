import type { CSSProperties, ReactNode } from 'react';
import { navigate } from '../router';
import { Nav } from '../shared_components/nav';
import { CONTACT_EMAIL } from './privacy';

const gunmetal = 'var(--gunmetal-black)';
const brownRed = 'var(--brown-red)';
const comic = 'var(--font-comic)';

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
    heading: 'Agreeing to these terms',
    body: (
      <p>
        These terms are between you and Atlas Of Us, a sole proprietorship, and cover atlas-of-us.com and its sites at
        business.atlas-of-us.com, soulmates.atlas-of-us.com and data.atlas-of-us.com. By creating an account or using the
        sites, you agree to them and to our <Link to="/privacy">Privacy Policy</Link>.
      </p>
    ),
  },
  {
    heading: 'Your account',
    body: (
      <ul>
        <li>You must be at least 13 years old to use the Atlas.</li>
        <li>Give us accurate information, and keep your password to yourself. You're responsible for what happens under your account.</li>
        <li>One person, one account. The phone number you sign in with must be yours.</li>
      </ul>
    ),
  },
  {
    heading: 'What the Atlas is, and what it is not',
    body: (
      <p>
        The Atlas maps your personality, skills, knowledge and abilities from what you tell it, and some of what it shows
        you is written by AI models. It's a tool for understanding yourself and deciding where to grow. It is not medical,
        psychological, legal, financial or career advice, and it doesn't diagnose anything. Talk to a qualified professional
        about decisions that need one.
      </p>
    ),
  },
  {
    heading: 'Your content',
    body: (
      <ul>
        <li>
          What you put into the Atlas stays yours. You give us permission to store it, process it and show it back to you,
          to others only as you choose, and as counted statistics as described in the Privacy Policy, so we can run the
          service.
        </li>
        <li>
          When you add other people, you're telling us you have a reasonable basis to share what you add about them, such
          as having their contact details in your own address book.
        </li>
      </ul>
    ),
  },
  {
    heading: 'Using the Atlas fairly',
    body: (
      <ul>
        <li>Don't break the law with it, or use it to harass, stalk or harm anyone.</li>
        <li>Don't try to get into other people's accounts or data, or past the limits we put on the service.</li>
        <li>Don't scrape the sites or overload them with automated requests. Your own agents may use your API key as intended.</li>
        <li>Don't upload anything you don't have the right to share.</li>
      </ul>
    ),
  },
  {
    heading: 'Credits and subscriptions',
    body: (
      <ul>
        <li>Payments are handled by Stripe. Prices are shown before you pay.</li>
        <li>Credits pay for premium features and don't expire. If a premium feature fails to finish, its credit is given back.</li>
        <li>
          A subscription renews each period until you cancel it, which you can do at any time from the Credits page. It
          keeps working until the end of the period you've paid for.
        </li>
        <li>Purchases are final, except where the law says otherwise. If something went wrong with one, email us at <Mail />.</li>
      </ul>
    ),
  },
  {
    heading: 'Text messages',
    body: (
      <>
        <p>
          <strong>Atlas of Us texts.</strong> We text a one-time code to the phone you sign up or reset your password with.
          If you check the box to get reminders when you create your account, we also text you occasional reminders about
          your Atlas, such as a personality chapter you haven't finished or a skill you're working on.
        </p>
        <ul>
          <li>Message frequency varies.</li>
          <li>Message and data rates may apply.</li>
          <li>Reply STOP to any reminder to stop them. We'll confirm, and send no more reminders after that.</li>
          <li>Reply HELP for help, or email us at <Mail />.</li>
          <li>Carriers aren't liable for delayed or undelivered messages.</li>
          <li>
            Agreeing to reminders isn't a condition of using the Atlas or buying anything. How we handle your number is in
            our <Link to="/privacy">Privacy Policy</Link>.
          </li>
        </ul>
      </>
    ),
  },
  {
    heading: 'Ending your account',
    body: (
      <p>
        You can ask us to delete your account at any time by emailing <Mail />. We may suspend or close an account that
        breaks these terms, and we'll tell you why.
      </p>
    ),
  },
  {
    heading: 'Disclaimers',
    body: (
      <p>
        The Atlas is provided as it is and as available, without warranties of any kind, to the extent the law allows. We
        work to keep it running and accurate, but we can't promise it will always be available, error free, or right about
        you.
      </p>
    ),
  },
  {
    heading: 'Limits on our liability',
    body: (
      <p>
        To the extent the law allows, Atlas Of Us isn't liable for indirect, incidental or consequential damages from using
        the Atlas, and our total liability to you is limited to what you paid us in the 12 months before the claim.
      </p>
    ),
  },
  {
    heading: 'Changes to these terms',
    body: (
      <p>
        When these terms change, we'll post the new version here with its date, and tell you in the app or by email if the
        change is significant. Using the Atlas after a change means you accept the new terms.
      </p>
    ),
  },
  {
    heading: 'Contact',
    body: (
      <p>
        Questions about these terms go to <Mail />.
      </p>
    ),
  },
];

//the terms of service, at /terms
export default function Terms() {
  return (
    <div style={styles.page} className="comic-page">
      <Nav />
      <h1 style={styles.title} className="comic-title">
        Terms of Service
      </h1>
      <article style={styles.panel} className="comic-panel">
        <p style={styles.updated}>Last updated {UPDATED}</p>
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
