import { request } from '../auth/api';
import type { Ability } from '../abilities/api';

//a fact about the user that's one of a few choices, such as which hand they use, with their answer
export interface Characteristic {
  id: string;
  name: string;
  question: string; //what Atlas asks
  description: string; //what it is, and what the Atlas does with it
  choices: string[];
  value: string | null; //one of the choices, or null when they haven't said
  everyone: number[]; //how many people in the Atlas gave each choice, in the order of choices, the user among them
}

export interface Characteristics {
  characteristics: Characteristic[]; //in the order they're asked
}

export const getCharacteristics = () => request<Characteristics>('GET', '/profile/characteristics');

//changes the user's characteristics, by id, each to one of its choices or to null to take the answer back; the rest
//stay as they are. Returns them, and the user's abilities when their sex changed, since who their readings are compared
//with moves every percentile
export const setCharacteristics = (change: Record<string, string | null>) =>
  request<{ characteristics: Characteristic[]; abilities: Ability[] | null }>('PUT', '/profile/characteristics', { characteristics: change });

//the characteristic that decides who the user's readings in Abilities are compared with
export const SEX = 'Sex';

//the hand the user uses most, left or right, when they've said it's one of them
export const handOf = (characteristics: Characteristic[]) => {
  const said = characteristics.find((c) => c.name === 'Handedness')?.value;
  return said === 'Left' || said === 'Right' ? said.toLowerCase() : null;
};

//the sex the user's readings are compared with, when they've said
export const sexOf = (characteristics: Characteristic[]) => characteristics.find((c) => c.name === SEX)?.value ?? null;
