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
	themeProgress: {} as Record<string, InstallerProgress | null>,
	pluginProgress: {} as Record<string, InstallerProgress | null>,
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
	const themeError = pluginSelf.updates?.themes?.error || '';
	const pluginError = pluginSelf.updates?.plugins?.error || '';
	return {
		...readOperations(),
		millenniumUpdates: pluginSelf.millenniumUpdates,
		updateErrorMessage: [themeError, pluginError].filter(Boolean).join('\n'),
		themeUpdates: pluginSelf.updates?.themes ?? null,
		pluginUpdates: pluginSelf.updates?.plugins ?? null,
		hasUpdateError: Boolean(pluginSelf.connectionFailed || themeError || pluginError),
		hasReceivedUpdates: Boolean(pluginSelf.hasCheckedForUpdates || pluginSelf.connectionFailed),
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

export const setUpdatingPlugin = (key: string, updating: boolean) => {
	operations.updatingPlugins = { ...operations.updatingPlugins, [key]: updating };
	notify();
};

export const setThemeProgress = (key: string, progress: InstallerProgress | null) => {
	operations.themeProgress = { ...operations.themeProgress, [key]: progress };
	notify();
};

export const setPluginProgress = (key: string, progress: InstallerProgress | null) => {
	operations.pluginProgress = { ...operations.pluginProgress, [key]: progress };
	notify();
};

export const refetchMillenniumUpdates = async (channel: MillenniumUpdateChannel): Promise<void> => {
	try {
		const updates = await backend.updater.checkMillenniumUpdate(channel);
		pluginSelf.millenniumUpdates = updates;
		notify();
	} catch {
		/* swallow — channel change shouldn't surface an update-check failure */
	}
};

/**
 * Module-level fetchAvailableUpdates — survives unmount so background update
 * completions can refresh the list without calling setState on a dead component.
 */
const mergePluginUpdateLists = (...lists: Array<PluginUpdateInfo[] | { error: string } | undefined>): PluginUpdateInfo[] | { error: string } => {
	const error = lists.find((list) => list && !Array.isArray(list)) as { error: string } | undefined;
	if (error) return error;
	return lists.filter(Array.isArray).flat() as PluginUpdateInfo[];
};

export const fetchAvailableUpdates = async (force: boolean = false): Promise<boolean> => {
	try {
		if (force || !pluginSelf.hasCheckedForUpdates) {
			const isFirstCheck = !pluginSelf.hasCheckedForUpdates;
			const updates = await backend.updater.getUpdates(force);
			pluginSelf.updates = { themes: updates.themes, plugins: mergePluginUpdateLists(updates.plugins, updates.starPlugins) };
			pluginSelf.hasCheckedForUpdates = true;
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
