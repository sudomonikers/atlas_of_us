import { request } from '../api';

//organization accounts on the data API at data.atlas-of-us.com: asking for one, billing, keys and usage
export const DATA_API = 'https://data.atlas-of-us.com';

export interface Organization {
  id: string;
  name: string;
  status: 'pending' | 'verified' | 'declined';
  role: 'owner' | 'member';
  billing: boolean; //whether billing is set up, so its keys are answered
  requested_at: string | null;
}

export interface Key {
  id: string;
  name: string;
  prefix: string; //the key's first characters, to tell keys apart
  created_at: string;
  last_used_at: string | null;
}

export interface Usage {
  this_month: number;
  days: { day: string; calls: number }[];
}

export const getOrganizations = () => request<Organization[]>('GET', '/organizations');
export const askForAccount = (name: string) => request<Organization>('POST', '/organizations', { name });

//sends the owner to Stripe to set up billing, or to manage it
export const setUpBilling = async (id: string) => {
  const { url } = await request<{ url: string }>('POST', `/organizations/${id}/checkout`);
  window.location.href = url;
};
export const manageBilling = async (id: string) => {
  const { url } = await request<{ url: string }>('POST', `/organizations/${id}/portal`);
  window.location.href = url;
};
//settles the checkout Stripe sent them back from
export const confirmBilling = (id: string, checkout: string) => request<void>('POST', `/organizations/${id}/confirm`, { checkout });

export const getKeys = (id: string) => request<Key[]>('GET', `/organizations/${id}/keys`);
//makes a key, and gives back the key itself: the one time it's seen
export const makeKey = (id: string, name: string) => request<{ key: string; api_key: Key }>('POST', `/organizations/${id}/keys`, { name });
export const revokeKey = (id: string, key: string) => request<void>('DELETE', `/organizations/${id}/keys/${key}`);

export const getUsage = (id: string) => request<Usage>('GET', `/organizations/${id}/usage`);

//an organization waiting for its account to be approved, for admins
export interface WaitingOrganization {
  id: string;
  name: string;
  requested_at: string | null;
  owner: string | null; //the name of whoever asked
  owner_email: string | null;
  worked_there: number; //how many people in the Atlas have worked there
}

export const listWaitingOrganizations = () => request<WaitingOrganization[]>('GET', '/organizations/pending');
export const decideOrganization = (id: string, approve: boolean) =>
  request<void>('POST', `/organizations/${id}/${approve ? 'approve' : 'decline'}`);

export const day = (at: string) => new Date(at).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
