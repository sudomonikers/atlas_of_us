import { request } from '../auth/api';
import { evidenceApi, type Evidence } from '../shared_components/evidence_api';

export type SkillStatus = 'stub' | 'filling' | 'ready' | 'failed';

//a skill's five levels, the Dreyfus model, by rank
export const LEVEL_NAMES = ['Novice', 'Advanced Beginner', 'Competent', 'Proficient', 'Expert'];

export interface SkillRef {
  id: string;
  name: string;
  status: SkillStatus;
}

//a skill as search and the gates show it, with the broader skills it's a kind of
export interface SkillSummary {
  id: string;
  name: string;
  description: string | null;
  status: SkillStatus;
  broader: SkillRef[];
}

//one of a skill's five Dreyfus levels. A stub's levels only have a rank and a name
export interface Level {
  rank: number; //1 (Novice) to 5 (Expert)
  name: string;
  description: string | null;
  observable_signs: string[] | null;
  example_evidence: string[] | null;
  version: number | null;
  trust: 'provisional' | 'established' | null;
  next_level: string | null; //what it takes to reach the next level. Missing on Expert and on a stub's levels
  traits: TraitRequirement[]; //the personality it takes, written on this level itself. Lower levels' carry up to it
  abilities: AbilityRequirement[]; //the abilities it takes, written on this level itself. Lower levels' carry up to it
  skills: SkillRequirement[]; //the other skills it needs, written on this level itself. Lower levels' carry up to it
  topics: TopicRequirement[]; //the levels of topics it needs knowledge of, written on this level itself. Lower levels' carry up to it
}

//a personality trait a level takes. `level` is where on the trait it pulls, above 0.5 for more of it and below for less
export interface TraitRequirement {
  name: string;
  level: number;
  strength: number; //how much it matters, 0 to 1
  reason: string;
}

//an ability a level takes. `level` is the score out of 1 the level takes, from 0.5 to 1
export interface AbilityRequirement {
  name: string;
  level: number;
  strength: number; //how much it matters, 0 to 1
  reason: string;
}

//how much of an ability a level takes, in words, as a score out of 100
export const abilityLevel = (level: number) => `a score of ${Math.round(level * 100)} or higher`;

//a level of another skill a level needs
export interface SkillRequirement extends SkillRef {
  rank: number; //the level of it that's needed
  strength: number; //how essential it is, 0 to 1
  reason: string;
}

//a level of a topic a level needs knowledge of
export interface TopicRequirement {
  id: string;
  name: string;
  status: SkillStatus; //topics go stub, filling, ready or failed, the same as skills
  rank: number; //the Bloom level of it that's needed, 1 (Remember) to 6 (Create)
  strength: number; //how essential it is, 0 to 1
  reason: string;
}

export interface Skill {
  id: string;
  name: string;
  description: string | null;
  aliases: string[];
  status: SkillStatus;
  levels: Level[]; //Novice to Expert
}

//what came of asking for a skill we don't have
export type AskOutcome =
  | { outcome: 'not_a_skill'; kind: 'personality' | 'topic' | 'ability' | 'other'; name: string } //it belongs to another module
  | { outcome: 'rejected'; reason: string } //nonsense, or a slur
  | { outcome: 'existing'; skill: SkillSummary } //a skill we already have
  | { outcome: 'created'; skill: SkillSummary }; //a new stub, ready to be opened

//a skill on the map of every skill, with the ids of the broader skills it's a kind of
export interface MapSkill extends SkillRef {
  broader: string[];
}

//every skill, for the Skills Explorer's map
export const getSkillMap = () => request<MapSkill[]>('GET', '/atlas/skills/map');

//the closest skills to what was typed, each with its broader skills
export const searchSkills = (q: string) => request<SkillSummary[]>('GET', `/atlas/skills/search?q=${encodeURIComponent(q)}`);

//runs the gates and the resolver on what the user typed
export const askForSkill = (query: string) => request<AskOutcome>('POST', '/atlas/skills', { query });

export const getSkill = (id: string) => request<Skill>('GET', `/atlas/skills/${encodeURIComponent(id)}`);

//asks for a stub or failed skill to be filled. Anything else is left as it is, so it's safe to call on every open, then
//poll getSkill until it's ready
export const requestFill = (id: string) => request<{ status: SkillStatus }>('POST', `/atlas/skills/${encodeURIComponent(id)}/fill`);

//a skill linked to another. A prerequisite carries how essential the strongest link between their levels is, 0 to 1
export interface Neighbor extends SkillRef {
  strength?: number;
}

//a page of the skills linked to a skill one way, and how many are linked that way in all
export interface Group {
  skills: Neighbor[];
  total: number;
}

//the ways skills link, and the ones that come a page at a time
export type GroupName = 'broader' | 'narrower' | 'needs' | 'leads_to' | 'similar';
export type PagedGroup = Exclude<GroupName, 'similar'>;

export interface Neighbors {
  skill: SkillRef & { description: string | null };
  broader: Group; //the skills it's a kind of
  narrower: Group; //the skills that are kinds of it
  needs: Group; //skills its levels require
  leads_to: Group; //skills whose levels require its levels
  similar: Group; //the closest skills by meaning, other than its broader and narrower ones
  traits: TraitLink[]; //every personality trait its levels take, strongest first
  abilities: AbilityLink[]; //every ability its levels take, strongest first
  topics: TopicLink[]; //every topic its levels need knowledge of, strongest first
}

//a topic a skill's levels need, with how essential the strongest of those links is, 0 to 1, and the deepest Bloom
//level of it any level needs, 1 (Remember) to 6 (Create)
export interface TopicLink {
  id: string;
  name: string;
  status: SkillStatus;
  strength: number;
  rank: number;
}

//a personality trait a skill's levels take, with how much the strongest of them matters, 0 to 1
export interface TraitLink {
  id: string;
  name: string;
  strength: number;
}

//an ability a skill's levels take, with how much the strongest of them matters, 0 to 1, and the most of it any
//level takes, as a score out of 1
export interface AbilityLink {
  id: string;
  name: string;
  strength: number;
  level: number;
}

//the skills around a skill: the first page of each way it links, and the skill itself without its levels
export const getNeighbors = (id: string) => request<Neighbors>('GET', `/atlas/skills/${encodeURIComponent(id)}/neighbors`);

//the next page of one way a skill links, from `skip`
export const getNeighborPage = (id: string, group: PagedGroup, skip: number) =>
  request<Group>('GET', `/atlas/skills/${encodeURIComponent(id)}/neighbors/${group}?skip=${skip}`);

//a personality trait and a page of the skills whose levels take it, strongest first, with how many take it in all
export interface TraitSkills {
  trait: { id: string; name: string; description: string | null; domain: string | null };
  skills: Neighbor[];
  total: number;
}

//the skills that take a trait, from `skip`. The route belongs to the Personality module
export const getTraitSkills = (id: string, skip = 0) =>
  request<TraitSkills>('GET', `/atlas/personality/traits/${encodeURIComponent(id)}/skills?skip=${skip}`);

//where the logged in user is with a skill: the Dreyfus level they've reached (ACHIEVED), if they've placed themselves
//on it, when they got there if they said, and their evidence for it
export interface Achievement {
  rank: number | null; //1 (Novice) to 5 (Expert)
  achieved_on: string | null; //YYYY-MM-DD
  evidence: Evidence[]; //oldest first
  goal: GoalLevel | null; //the level they want to reach, if they've set a goal
  hours_per_week: number | null; //how much they practice it, if they've said
  feelings: Feeling[]; //how they feel about it
}

//the level of a skill someone wants to reach, and when by if they said
export interface GoalLevel {
  rank: number;
  by: string | null; //YYYY-MM-DD
}

//a skill someone has placed themselves on, with the level they've reached, when, and their evidence
export interface AchievedSkill {
  skill: SkillRef;
  rank: number;
  achieved_on: string | null; //YYYY-MM-DD
  updated_at: string;
  evidence: Evidence[];
}

const achievementPath = (id: string) => `/profile/skills/${encodeURIComponent(id)}/achievement`;

export const getAchievement = (id: string) => request<Achievement>('GET', achievementPath(id));

//places the logged in user at one of a ready skill's levels, in place of any they were at before, with when they got
//there if they say
export const setAchievement = (id: string, rank: number, achievedOn: string | null) =>
  request<void>('PUT', achievementPath(id), { rank, achieved_on: achievedOn });

//takes the logged in user off a skill, with all their evidence for it
export const removeAchievement = (id: string) => request<void>('DELETE', achievementPath(id));

//adding the logged in user's evidence about a skill, once they've placed themselves on it
export const skillEvidence = (id: string) => evidenceApi(`/profile/skills/${encodeURIComponent(id)}`);

//every skill the logged in user has placed themselves on, highest level first
export const getAchievements = () => request<AchievedSkill[]>('GET', '/profile/skills/achievements');

//when someone reached a level, YYYY-MM-DD, as a month and year, e.g. March 2024
export function monthYear(date: string) {
  const [y, m, d] = date.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { month: 'long', year: 'numeric' });
}

//what a level of a skill takes, and where the logged in user is with each requirement. Each requirement carries up from
//the highest level at or below it that names it, strongest first
export interface Requirements {
  skills: (SkillRequirement & { yours: number | null })[]; //yours: the level they've reached in it
  topics: (TopicRequirement & { yours: number | null })[]; //yours: the Bloom level they've reached in it
  traits: (TraitRequirement & { yours: number | null })[]; //yours: their score on it, 0 to 1, if they've been measured
  abilities: (AbilityRequirement & { yours: number | null })[]; //yours: where they stand on it, 0 to 1, if anything says
}

//what it takes to reach the next level of a skill the logged in user is on
export interface NextStep extends Requirements {
  skill_id: string;
  rank: number; //the next level
  next_level: string | null; //what it takes to get there, from the level they're at
}

//the next level of every ready skill the logged in user is on below Expert
export const getNextSteps = () => request<NextStep[]>('GET', '/profile/skills/next-steps');

//a skill of the logged in user's that a suggestion comes from, with the level they're at when it needs the suggestion
export interface SuggestedBy {
  id: string;
  name: string;
  rank?: number;
}

//a skill the logged in user probably has but hasn't placed themselves on: one their skills' levels need, or one their
//skills are a kind of
export interface Suggestion {
  skill: SkillRef;
  rank: number | null; //the highest level of it their skills need. Null when it's only a broader skill
  needed_by: SuggestedBy[];
  kind_of: SuggestedBy[];
}

//the skills the logged in user probably has, most essential first
export const getSuggestions = () => request<Suggestion[]>('GET', '/profile/skills/suggestions');

//says the logged in user doesn't have a skill, so it isn't suggested again. Placing themselves on it takes this back
export const doesNotHave = (id: string) => request<void>('PUT', `/profile/skills/${encodeURIComponent(id)}/does-not-have`);

//a trait a skill's levels take, where the level pulls on it, and the logged in user's score on it, 0 to 1
export interface FitTrait {
  name: string;
  level: number;
  yours: number;
}

//a skill and how well the logged in user's personality suits it, 0 to 1, with the traits that say the most about that
export interface Fit {
  skill: SkillRef;
  fit: number;
  traits: FitTrait[];
}

export interface Fits {
  measured: boolean; //whether the user has any trait scores yet
  natural: Fit[]; //skills they haven't added that suit them best, best first
  against: Fit[]; //skills they're at Competent or above in that suit them least, least first
}

//how well the logged in user's personality suits skills
export const getPersonalityFits = () => request<Fits>('GET', '/profile/skills/personality-fits');

//a level someone reached in a skill, and when
export interface TimelineStep {
  rank: number;
  on: string; //YYYY-MM-DD
}

//a skill the logged in user is on, and the levels they've reached in it, earliest first
export interface TimelineSkill {
  skill: SkillRef;
  steps: TimelineStep[];
}

//the logged in user's timeline, the skill they started earliest first
export const getTimeline = () => request<TimelineSkill[]>('GET', '/profile/skills/timeline');

//a level of a skill the logged in user wants to reach, where they are now, and what the level takes
export interface Goal extends Requirements {
  skill: SkillRef;
  rank: number; //the level they want to reach
  by: string | null; //YYYY-MM-DD
  set_at: string;
  current: number | null; //the level they're at now, if they've placed themselves on the skill
  reached_on: string | null; //YYYY-MM-DD, when they first reached it or a level above, once they have
  description: string | null; //what the level is
}

//the logged in user's goals: the ones still to reach first, soonest date first, then the ones they've reached
export const getGoals = () => request<Goal[]>('GET', '/profile/skills/goals');

const goalPath = (id: string) => `/profile/skills/${encodeURIComponent(id)}/goal`;

//sets the level of a skill the logged in user wants to reach, above the one they're at, and when by if they say
export const setGoal = (id: string, rank: number, by: string | null) => request<void>('PUT', goalPath(id), { rank, by });

//clears the logged in user's goal for a skill
export const clearGoal = (id: string) => request<void>('DELETE', goalPath(id));

//a skill the logged in user is on, how much they practice it, and whether that makes it look rusty (Proficient or above
//with no practice) or stuck on a plateau (lots of practice and no new level for a long time)
export interface Practice {
  skill: SkillRef;
  rank: number; //the level they're at
  hours_per_week: number | null; //null until they say
  at_level_since: string; //YYYY-MM-DD, when they reached the level they're at
  flag: 'rusty' | 'plateau' | null;
}

//every skill the logged in user is on with how much they practice it, the most practiced first
export const getPractice = () => request<Practice[]>('GET', '/profile/skills/practice');

//the most hours a week anyone can say they practice a skill, as the api allows
export const MAX_PRACTICE_HOURS = 100;

//sets how many hours a week the logged in user practices a skill they're on. 0 says they don't practice it now
export const setPractice = (id: string, hoursPerWeek: number) =>
  request<void>('PUT', `/profile/skills/${encodeURIComponent(id)}/practice`, { hours_per_week: hoursPerWeek });

//hours a week in words, e.g. "1.5 hours a week"
export function hoursAWeek(hours: number) {
  return `${hours} hour${hours === 1 ? '' : 's'} a week`;
}

//a skill's practice button: how much the user practices it, or a question until they've said
export function practiceLabel(hours: number | null) {
  return hours === null ? 'How much do you practice?' : `Practice: ${hours ? hoursAWeek(hours) : 'none right now'}`;
}

//the ways someone can feel about a skill. They stack, so someone can like and dislike a skill for different reasons
export type FeelingKind = 'likes' | 'dislikes' | 'bored_by' | 'intimidated_by';

//each feeling as the user picks it, and as a short word for a summary
export const FEELINGS: { kind: FeelingKind; label: string; short: string }[] = [
  { kind: 'likes', label: 'I like it', short: 'Like' },
  { kind: 'dislikes', label: 'I dislike it', short: 'Dislike' },
  { kind: 'bored_by', label: 'It bores me', short: 'Bored' },
  { kind: 'intimidated_by', label: 'It intimidates me', short: 'Intimidated' },
];

//how strongly someone feels something, from a little to a lot
export const INTENSITIES = [
  { label: 'A little', value: 1 / 3 },
  { label: 'Quite a bit', value: 2 / 3 },
  { label: 'A lot', value: 1 },
];

//a way someone feels about a skill, how strongly, above 0 up to 1, and why if they said
export interface Feeling {
  kind: FeelingKind;
  intensity: number;
  reason: string | null;
}

//how someone feels about a skill, in the order of FEELINGS
export interface SkillFeelings {
  skill_id: string;
  feelings: Feeling[];
}

//every skill the logged in user has feelings about
export const getFeelings = () => request<SkillFeelings[]>('GET', '/profile/skills/feelings');

//sets every way the logged in user feels about a skill, in place of what they felt before. An empty list clears them
export const setFeelings = (id: string, feelings: Feeling[]) => request<void>('PUT', `/profile/skills/${encodeURIComponent(id)}/feelings`, feelings);

//a skill's feelings button: the feelings in short, or a question until they've said any
export function feelingsLabel(feelings: Feeling[]) {
  return feelings.length ? `Feelings: ${feelings.map(({ kind }) => FEELINGS.find((f) => f.kind === kind)?.short).join(', ')}` : 'How do you feel about it?';
}
