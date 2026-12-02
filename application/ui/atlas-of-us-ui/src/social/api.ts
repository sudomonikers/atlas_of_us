import { request } from '../auth/api';

//the people in your life and how you know them: friends, family and the people you work with, and where each works.
//Someone who isn't on the Atlas yet is a stub everyone who knows them shares, until they make an account. Your people
//are seen by anyone when your profile is public

export type LinkType = 'friend' | 'family' | 'work';

//the kinds of each type, and how each reads in "Jane is your ___". A kind is what the person at the end of a link is to
//the one at its start
export const KINDS: Record<LinkType, [string, string][]> = {
  friend: [['acquaintance', 'acquaintance'], ['friend', 'friend'], ['close_friend', 'close friend'], ['best_friend', 'best friend']],
  family: [
    ['parent', 'parent'], ['child', 'child'], ['sibling', 'sibling'], ['partner', 'partner'], ['grandparent', 'grandparent'],
    ['grandchild', 'grandchild'], ['aunt_uncle', 'aunt or uncle'], ['niece_nephew', 'niece or nephew'], ['cousin', 'cousin'],
    ['in_law', 'in-law'], ['other', 'relative'],
  ],
  work: [
    ['colleague', 'colleague'], ['manager', 'manager'], ['report', 'direct report'], ['mentor', 'mentor'], ['mentee', 'mentee'],
    ['client', 'client'], ['contact', 'professional contact'],
  ],
};

export const TYPE_NAMES: Record<LinkType, string> = { friend: 'Friends', family: 'Family', work: 'Work' };

export const kindName = (type: LinkType, kind: string) => KINDS[type].find(([k]) => k === kind)?.[1] ?? kind;

//every kind of link, grouped by type, as the options of a Select. Each value is "type:kind"
export const LINK_GROUPS = (Object.keys(KINDS) as LinkType[]).map((type) => ({
  label: TYPE_NAMES[type],
  options: KINDS[type].map(([kind, label]) => ({ value: `${type}:${kind}`, label })),
}));

export interface Contact {
  id: string;
  name: string;
  emails: string[];
  phones: string[];
  linkedin: string | null;
  note: string | null; //yours, about them
  source: string | null; //manual, linkedin, vcard or google
  account: boolean; //whether they've made an account, and so set their own name
  username: string | null; //their Atlas profile, when it's public
}

export interface Relationship {
  id: string;
  from: string;
  to: string;
  type: LinkType;
  kind: string; //what `to` is to `from`
  closeness: number | null; //1 to 5
  since: string | null;
  note: string | null;
}

//"Jane is your manager", or "Bob is Jane's sibling"
export const sentence = (r: Relationship, names: Map<string, string>) => {
  const to = names.get(r.to) ?? 'Someone';
  const from = names.get(r.from);
  const whose = from === 'You' ? 'your' : `${from ?? 'someone'}'s`;
  return `${to === 'You' ? 'You are' : `${to} is`} ${whose} ${kindName(r.type, r.kind)}`;
};

export interface Job {
  id: string;
  person: string;
  organization: string;
  title: string | null;
  from: string | null;
  to: string | null;
}

export interface Network {
  me: string;
  name: string;
  people: Contact[];
  relationships: Relationship[];
  jobs: Job[];
}

export interface Card {
  name: string;
  emails: string[];
  phones: string[];
  linkedin: string | null;
  note: string | null;
}

export interface Link {
  from: string;
  to: string;
  type: LinkType;
  kind: string;
  closeness: number | null;
  since: string | null;
}

export interface Work {
  person: string;
  organization: string;
  title: string | null;
  from: string | null;
  to: string | null;
}

export const getNetwork = () => request<Network>('GET', '/social');
export const getPeopleOf = (username: string) => request<Network>('GET', `/social/u/${encodeURIComponent(username)}`); //when their profile is public
export const addPerson = (card: Card) => request<Network & { id: string }>('POST', '/social/people', card); //with who was added
export const editPerson = (id: string, card: Card) => request<Network>('PATCH', `/social/people/${encodeURIComponent(id)}`, card);
export const removePerson = (id: string) => request<Network>('DELETE', `/social/people/${encodeURIComponent(id)}`);
export const setRelationship = (link: Link) => request<Network>('POST', '/social/relationships', link);
export const removeRelationship = (id: string) => request<Network>('DELETE', `/social/relationships/${encodeURIComponent(id)}`);
export const setJob = (work: Work) => request<Network>('POST', '/social/jobs', work);
export const removeJob = (id: string) => request<Network>('DELETE', `/social/jobs/${encodeURIComponent(id)}`);

//importing: the export goes straight to the evidence bucket, Atlas reads it, and you change and confirm who
//it found

export interface Suggestion {
  type: LinkType;
  kind: string;
  why: string;
}

export interface Candidate {
  index: number;
  name: string;
  emails: string[];
  phones: string[];
  linkedin: string | null;
  organization: string | null;
  title: string | null;
  hints: string[];
  connected_on: string | null;
  suggestion: Suggestion | null;
  existing: string | null; //the id of the one of your people this is already
  full_name: boolean; //whether the export gave their name as a given and a family name
  check_name: boolean; //whether their name may not be their full name, such as "Mom" or an emoji, for you to check
}

export interface Position {
  organization: string;
  title: string | null;
  from: string | null;
  to: string | null;
}

export interface Import {
  status: 'none' | 'reading' | 'ready' | 'failed';
  file_name: string | null;
  source: 'linkedin' | 'vcard' | 'google' | null;
  contacts: Candidate[];
  positions: Position[];
}

export interface Chosen {
  index: number;
  name: string; //as you confirmed it
  type: LinkType | null;
  kind: string | null;
  closeness: number | null;
}

export interface Imported {
  people: number;
  relationships: number;
  jobs: number;
}

export const MAX_EXPORT_MB = 20;

//whether a name still needs checking before someone's added under it, as the api checks it: one with anything but
//letters, spaces and - ' . , in it, such as an emoji or a number, or one word that isn't the export's own given and
//family name (`full`)
export const checkName = (name: string, full: boolean) => {
  const words = name.split(/\s+/).filter((w) => /\p{Alphabetic}/u.test(w)).length;
  return !/^[\p{Alphabetic}\p{M}\s\-'\u2019.,]*$/u.test(name) || (!full && words < 2);
};

const contentType = (file: File) => {
  const name = file.name.toLowerCase();
  if (name.endsWith('.zip')) return 'application/zip';
  if (name.endsWith('.vcf') || name.endsWith('.vcard')) return 'text/vcard';
  if (name.endsWith('.csv')) return 'text/csv';
  throw new Error('Upload a LinkedIn export (.zip or .csv), a vCard file (.vcf) or a Google Contacts .csv.');
};

export const getImport = () => request<Import>('GET', '/social/import');

export const importContacts = async (file: File): Promise<Import> => {
  const type = contentType(file);
  const { upload_id, url } = await request<{ upload_id: string; url: string }>('POST', '/social/import/uploads', { size: file.size, content_type: type });
  const sent = await fetch(url, { method: 'PUT', headers: { 'Content-Type': type }, body: file }).catch(() => undefined);
  if (!sent?.ok) throw new Error("I couldn't send your export. Try again?");
  return request<Import>('POST', '/social/import/read', { upload_id, file_name: file.name });
};

export const confirmImport = (chosen: Chosen[], positions: boolean) => request<Imported>('POST', '/social/import/confirm', { chosen, positions });

export const discardImport = () => request<void>('DELETE', '/social/import');
