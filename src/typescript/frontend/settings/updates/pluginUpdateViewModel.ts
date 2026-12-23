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

import { formatString, locale, SteamLocale, tryResolveLocale } from '../../utils/localization-manager';
import { backend } from '../../utils/ffi';
import { Utils } from '../../utils';
import { waitForInstallerComplete } from '../../utils/installer-progress';
import { PluginUpdateInfo } from '../../types';
import type { UpdateContextProviderState } from './model';

import { runPluginTasks, UpdateFailure } from './tasks';
import { readOperations } from './updateStore';

export const PluginUpdateKey = (item: PluginUpdateInfo) => item.id || item.pluginDirectory;

export const StartPluginUpdate = (ctx: UpdateContextProviderState, item: PluginUpdateInfo) => StartAllPluginUpdates(ctx, [item]);

export async function StartAllPluginUpdates(ctx: UpdateContextProviderState, updates: PluginUpdateInfo[]) {
	const pending = new Map<string, { item: PluginUpdateInfo; name: string; label: string; commit: string }>();
	for (const update of updates) {
		const key = PluginUpdateKey(update);
		const name = update.pluginInfo?.pluginJson?.name;
		const commit = update.pluginInfo?.commitId;
		if (key && name && commit && !readOperations().updatingPlugins[key])
			pending.set(key, { item: update, name, commit, label: update.pluginInfo?.pluginJson?.common_name ?? name });
	}
	if (!pending.size) return;
	const tasks = Array.from(pending, ([key, { item, name, label, commit }]) => {
		ctx.setPluginProgress(key, { statusText: locale.strPreparing, progress: 0 });
		return {
			name,
			label,
			async install() {
				const result = await backend.plugins.update(item.id, item.pluginDirectory, commit);
				if (!(result?.opId > 0)) throw new UpdateFailure('UPDATE_INVALID_OPERATION', 'plugin');
				return waitForInstallerComplete(result.opId, ({ progress, status }) => ctx.setPluginProgress(key, { statusText: tryResolveLocale(status), progress }));
			},
			finish(success: boolean) {
				ctx.setPluginProgress(key, success ? { statusText: locale.strComplete, progress: 100 } : { statusText: formatString(locale.updateFailed, name), progress: 0 });
			},
		};
	});
	let failed = tasks.map((task) => task.label);
	const shown = new Set<string>();
	const showFailures = async (labels: string[]) => {
		if (!labels.length) return;
		await Utils.ShowMessageBox(formatString(locale.updateFailed, labels.join(', ')), SteamLocale('#Generic_Error'), { bAlertDialog: true });
		labels.forEach((label) => shown.add(label));
	};
	ctx.setUpdatingPlugins(pending.keys(), true);
	try {
		const plugins = await backend.plugins.getPlugins();
		const enabled = new Set(plugins.filter((plugin) => plugin.enabled).map((plugin) => plugin.data.name));
		failed = await runPluginTasks(
			tasks,
			enabled,
			(name) => backend.plugins.stop(name),
			async (names, failures) => {
				// Restoring the backends can reload this JS context before the FFI reply arrives.
				await showFailures(failures).catch(console.error);
				try {
					sessionStorage.setItem('millennium-settings-tab', '/millennium/settings/updates');
				} catch {
					/* Storage is optional. */
				}
				await backend.plugins.togglePlugin(JSON.stringify(names.map((plugin_name) => ({ plugin_name, enabled: true }))));
			},
		);
	} catch (error) {
		console.error(new UpdateFailure('UPDATE_BATCH_FAILED', 'plugin', error));
	} finally {
		ctx.setUpdatingPlugins(pending.keys(), false);
		for (const key of pending.keys()) ctx.setPluginProgress(key, null);
		void ctx.fetchAvailableUpdates(true);
	}
	await showFailures(failed.filter((label) => !shown.has(label)));
}
