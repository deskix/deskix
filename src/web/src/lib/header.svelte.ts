import type { Snippet } from 'svelte';

export interface HeaderCrumb {
	label: string;
	href?: string;
	mono?: boolean;
}

export interface HeaderState {
	crumbs: HeaderCrumb[];
	statusDot: 'online' | 'offline' | 'switching' | null;
	statusText: string;
	badge: string;
	dirty: boolean;
	metrics: Snippet | null;
	actions: Snippet | null;
}

const EMPTY_HEADER: HeaderState = {
	crumbs: [],
	statusDot: null,
	statusText: '',
	badge: '',
	dirty: false,
	metrics: null,
	actions: null
};

class HeaderStore {
	crumbs = $state<HeaderCrumb[]>([]);
	statusDot = $state<'online' | 'offline' | 'switching' | null>(null);
	statusText = $state('');
	badge = $state('');
	dirty = $state(false);
	metrics = $state<Snippet | null>(null);
	actions = $state<Snippet | null>(null);

	private owner: symbol | null = null;

	set(owner: symbol, next: Partial<HeaderState>): void {
		this.owner = owner;
		this.crumbs = next.crumbs ?? EMPTY_HEADER.crumbs;
		this.statusDot = next.statusDot ?? EMPTY_HEADER.statusDot;
		this.statusText = next.statusText ?? EMPTY_HEADER.statusText;
		this.badge = next.badge ?? EMPTY_HEADER.badge;
		this.dirty = next.dirty ?? EMPTY_HEADER.dirty;
		this.metrics = next.metrics ?? EMPTY_HEADER.metrics;
		this.actions = next.actions ?? EMPTY_HEADER.actions;
	}

	clear(owner: symbol): void {
		if (this.owner !== owner) return;
		this.owner = null;
		this.crumbs = [];
		this.statusDot = null;
		this.statusText = '';
		this.badge = '';
		this.dirty = false;
		this.metrics = null;
		this.actions = null;
	}
}

export const headerState = new HeaderStore();
