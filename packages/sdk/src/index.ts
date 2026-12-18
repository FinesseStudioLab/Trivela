export interface Campaign {
  id: string;
  name: string;
  slug: string;
  description: string;
  active: boolean;
  featured?: boolean;
  rewardPerAction: number;
  startDate: string | null;
  endDate: string | null;
  hidden: boolean;
  hiddenReason: string | null;
  contractId: string | null;
  status: 'draft' | 'published' | 'active' | 'upcoming' | 'ended';
  createdAt: string;
  updatedAt: string;
}

export interface CampaignListResponse {
  data: Campaign[];
  cursor?: string;
}

export interface CampaignStats {
  campaignId: string;
  onChainSynced: boolean;
  range: string;
  summary: Record<string, unknown>;
  registrationsByDay: Record<string, unknown>[];
  pointsByDay: Record<string, unknown>[];
}

export class Trivela {
  private apiUrl: string;
  private wallet?: unknown;

  constructor(config: { apiUrl: string; network?: string; wallet?: unknown }) {
    this.apiUrl = config.apiUrl;
    this.wallet = config.wallet;
  }

  campaigns = {
    list: async (params?: { cursor?: string }) => {
      const url = new URL(`${this.apiUrl}/api/v1/campaigns`);
      if (params?.cursor) url.searchParams.set('cursor', params.cursor);
      const res = await fetch(url.toString());
      if (!res.ok) throw new Error(`Failed to list campaigns: ${res.statusText}`);
      return res.json() as Promise<CampaignListResponse>;
    },

    get: async (id: string): Promise<Campaign> => {
      const res = await fetch(`${this.apiUrl}/api/v1/campaigns/${id}`);
      if (!res.ok) throw new Error(`Campaign not found: ${id}`);
      return res.json() as Promise<Campaign>;
    },

    stats: async (id: string, range?: '7d' | '30d' | 'all'): Promise<CampaignStats> => {
      const url = new URL(`${this.apiUrl}/api/v1/campaigns/${id}/stats`);
      if (range) url.searchParams.set('range', range);
      const res = await fetch(url.toString());
      if (!res.ok) throw new Error(`Failed to get campaign stats: ${res.statusText}`);
      return res.json() as Promise<CampaignStats>;
    },
  };

  rewards = {
    balance: async (address: string) => {
      const res = await fetch(`${this.apiUrl}/api/v1/rewards/${address}/balance`);
      if (!res.ok) throw new Error('Failed to fetch balance');
      return res.json();
    },
  };
}

export default Trivela;
