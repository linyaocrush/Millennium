/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

import { latestRequest, UpdateFailure } from './tasks';
import { progressStore } from './progressStore';
import { backend } from '../../utils/ffi';
import { pluginSelf, sleep } from '@steambrew/sdk';
import type { InstallerProgress } from './model';
import { MillenniumUpdateChannel, PluginUpdateInfo } from '../../types';
import { notificationService } from '../../utils/update-notification-service';
import { settingsManager } from '../../utils/settings-manager';

/**
 * Module-level operation state that survives component unmount/remount.
 * When the user navigates away from settings and comes back, ongoing update
 * state is preserved here and re-read by the newly mounted provider.
 */
const operations = {
	updatingThemes: {} as Record<string, boolean>,
	updatingPlugins: {} as Record<string, boolean>,
};

const subscribers = new Set<() => void>();

export function subscribe(listener: () => void) {
	subscribers.add(listener);
	return () => subscribers.delete(listener);
}

function notify() {
	for (const listener of subscribers) listener();
}

export function readOperations() {
	return { ...operations };
}

export function readUpdates() {
	const coreError = pluginSelf.millenniumUpdates?.error;
	const themeError = pluginSelf.updates?.themes?.error || '';
	const pluginError = pluginSelf.updates?.plugins?.error || '';
	const themeUpdates = Array.isArray(pluginSelf.updates?.themes) ? pluginSelf.updates.themes : null;
	const pluginUpdates = Array.isArray(pluginSelf.updates?.plugins) ? pluginSelf.updates.plugins : null;
	const hasResults = Boolean(pluginSelf.millenniumUpdates?.hasUpdate || themeUpdates?.length || pluginUpdates?.some((item: PluginUpdateInfo) => item.hasUpdate));
	return {
		...readOperations(),
		millenniumUpdates: pluginSelf.millenniumUpdates,
		updateErrorMessage: [coreError, themeError, pluginError].filter(Boolean).join('\n'),
		themeUpdates,
		pluginUpdates,
		hasUpdateError: Boolean(pluginSelf.connectionFailed || themeError || pluginError || coreError),
		hasReceivedUpdates:
			hasResults || (Boolean(pluginSelf.hasCheckedForUpdates || pluginSelf.connectionFailed || themeError || pluginError) && !pluginSelf.millenniumUpdates?.checking),
	};
}

export function isAnyUpdating() {
	return Object.values(operations.updatingThemes).some(Boolean) || Object.values(operations.updatingPlugins).some(Boolean);
}

/** Stable setter functions provided via context — safe to capture in async closures. */
export const setUpdatingTheme = (key: string, updating: boolean) => {
	operations.updatingThemes = { ...operations.updatingThemes, [key]: updating };
	notify();
};

export const setUpdatingPlugins = (keys: Iterable<string>, updating: boolean) => {
	const next = { ...operations.updatingPlugins };
	for (const key of keys) {
		if (updating) next[key] = true;
		else delete next[key];
	}
	operations.updatingPlugins = next;
	notify();
};

export const setThemeProgress = (key: string, value: InstallerProgress | null) => progressStore.set('theme:' + key, value);
export const setPluginProgress = (key: string, value: InstallerProgress | null) => progressStore.set('plugin:' + key, value);

const checkCore = latestRequest(
	async (channel: MillenniumUpdateChannel | 'status') => {
		const result = await backend.updater.checkMillenniumUpdate(channel);
		if (!result || result.superseded || (channel !== 'status' && result.channel && channel !== result.channel)) throw new UpdateFailure('UPDATE_CHANNEL_CHANGED', 'core');
		return result;
	},
	(result) => {
		pluginSelf.millenniumUpdates = result;
		notify();
	},
	(error) => {
		console.error(error);
		pluginSelf.millenniumUpdates = { hasUpdate: false, error: error instanceof UpdateFailure ? error.code : 'UPDATE_NETWORK_ERROR' };
		notify();
	},
);

let manualCheck = false;
export async function finishStartupCheck() {
	let delay = 250;
	while (!manualCheck && pluginSelf.millenniumUpdates?.checking) {
		await sleep(delay);
		if (manualCheck) return;
		await checkCore('status');
		delay = Math.min(delay * 2, 2000);
	}
	if (!manualCheck) void notificationService.showNotifications();
}

export const refetchMillenniumUpdates = (channel: MillenniumUpdateChannel) => {
	manualCheck = true;
	pluginSelf.millenniumUpdates = { checking: true, hasUpdate: false, channel };
	notify();
	return checkCore(channel);
};

export async function recheckAll() {
	const { general } = await settingsManager.whenReady();
	await Promise.all([fetchAvailableUpdates(true), refetchMillenniumUpdates(general.millenniumUpdateChannel)]);
}

/**
 * Module-level fetchAvailableUpdates — survives unmount so background update
 * completions can refresh the list without calling setState on a dead component.
 */
const mergePluginUpdateLists = (...lists: Array<PluginUpdateInfo[] | { error: string } | undefined>): PluginUpdateInfo[] | { error: string } => {
	const error = lists.find((list) => list && !Array.isArray(list)) as { error: string } | undefined;
	if (error) return error;
	return lists.filter(Array.isArray).flat() as PluginUpdateInfo[];
};

const loadUpdates = async (force: boolean = false): Promise<boolean> => {
	try {
		if (force || !pluginSelf.hasCheckedForUpdates) {
			const isFirstCheck = !pluginSelf.hasCheckedForUpdates;
			const updates = await backend.updater.getUpdates(force);
			pluginSelf.updates = { themes: updates.themes, plugins: mergePluginUpdateLists(updates.plugins, updates.starPlugins) };
			pluginSelf.hasCheckedForUpdates = !pluginSelf.updates.themes?.error && !pluginSelf.updates.plugins?.error;
			if (isFirstCheck && (await settingsManager.whenReady()).general.shouldShowThemePluginUpdateNotifications) {
				sleep(5000).then(notificationService.notifyLibraryUpdates);
			}
		}
		pluginSelf.connectionFailed = false;
		notify();
		return true;
	} catch {
		pluginSelf.connectionFailed = true;
		notify();
		return false;
	}
};

let libraryRequest: Promise<boolean> | undefined;
let refreshQueued = false;
export function fetchAvailableUpdates(force = false): Promise<boolean> {
	if (libraryRequest) {
		refreshQueued ||= force;
		return libraryRequest;
	}
	libraryRequest = (async () => {
		try {
			let result = await loadUpdates(force);
			while (refreshQueued) {
				refreshQueued = false;
				result = await loadUpdates(true);
			}
			return result;
		} finally {
			libraryRequest = undefined;
		}
	})();
	return libraryRequest;
}
