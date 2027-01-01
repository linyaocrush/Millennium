export type StoreKind = 'theme' | 'plugin';

export interface StoreItem {
	id: string;
	kind: StoreKind;
	name: string;
	author: string;
	description: string;
	downloads: number;
	tags: string[];
	image: string;
	owner: string;
	repo: string;
	pluginName: string;
	updatedAt: string;
	official: boolean;
	webUrl: string;
	githubUrl: string;
	revision?: string;
	updateAvailable?: boolean;
	installed?: boolean;
	localName?: string;
	enabled?: boolean;
}

export interface StoreInstalled {
	kind: StoreKind;
	localName: string;
	name: string;
	owner: string;
	repo: string;
	pluginName: string;
	enabled: boolean;
	sourceId?: string;
	revision?: string;
}

export interface StoreOperation {
	opId: number;
	id: string;
	kind: StoreKind;
	status: string;
	progress: number;
	isComplete: boolean;
	success?: boolean;
	error?: string;
	update?: boolean;
}

export interface StoreListResponse {
	items: StoreItem[];
	stale: boolean;
	error?: string;
}
export interface StoreDetailResponse extends StoreItem {
	readme: string;
	readmeBaseUrl: string;
	readmeError?: string;
}
export interface StoreStatusResponse {
	items: StoreInstalled[];
	operations: StoreOperation[];
	error?: string;
}
export interface StoreUpdatesResponse {
	items: StoreItem[];
	error?: string;
}
