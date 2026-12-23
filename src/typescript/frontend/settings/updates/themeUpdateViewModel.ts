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

import { pluginSelf } from '@steambrew/sdk';
import { formatString, locale, SteamLocale, tryResolveLocale } from '../../utils/localization-manager';
import { backend } from '../../utils/ffi';
import { ThemeItem } from '../../types';
import { Utils } from '../../utils';
import { waitForInstallerComplete } from '../../utils/installer-progress';
import type { UpdateContextProviderState, UpdateItemType } from './model';

import { readOperations } from './updateStore';
import { UpdateFailure } from './tasks';

export async function StartThemeUpdate(ctx: UpdateContextProviderState, updateObject: UpdateItemType) {
	const key = updateObject.native;
	const { setUpdatingTheme, setThemeProgress, fetchAvailableUpdates } = ctx;
	if (readOperations().updatingThemes[key]) return;

	setUpdatingTheme(key, true);
	setThemeProgress(key, { statusText: locale.strPreparing, progress: 0 });

	try {
		const result = await backend.themes.update(updateObject.native);
		const opId = result?.opId;
		if (!(opId > 0)) throw new UpdateFailure('UPDATE_INVALID_OPERATION', 'theme');

		const updateSuccess = await waitForInstallerComplete(opId, ({ progress, status }) => {
			setThemeProgress(key, { statusText: tryResolveLocale(status), progress });
		});

		if (updateSuccess) {
			setThemeProgress(key, { statusText: locale.strFinishedUpdating, progress: 100 });
			await fetchAvailableUpdates(true);
			const activeTheme: ThemeItem = pluginSelf.activeTheme;

			if (activeTheme?.native === updateObject?.native) {
				const reload = await Utils.ShowMessageBox(formatString(locale.updateSuccessfulRestart, updateObject?.name), SteamLocale('#Settings_RestartRequired_Title'));
				reload && SteamClient.Browser.RestartJSContext();
			}
		} else throw new UpdateFailure('UPDATE_INSTALL_FAILED', 'theme');
	} catch (error) {
		console.error(error);
		await Utils.ShowMessageBox(formatString(locale.updateFailed, updateObject?.name), SteamLocale('#Generic_Error'));
	} finally {
		setUpdatingTheme(key, false);
		setThemeProgress(key, null);
	}
}
