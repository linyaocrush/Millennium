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

import { DialogButton, Field, joinClassNames } from '@steambrew/sdk';
import { SettingsDialogSubHeader } from '../../components/SteamComponents';
import { Utils } from '../../utils';
import { UpdateCard } from './UpdateCard';
import { PluginUpdateInfo } from '../../types';
import { IconButtonWithText } from '../../components/IconButton';
import { MillenniumIcons } from '../../components/Icons';
import { settingsClasses } from '../../utils/classes';
import { locale } from '../../utils/localization-manager';
import { useUpdateContext } from './useUpdateContext';
import { PluginUpdateKey, StartPluginUpdate, StartAllPluginUpdates } from './pluginUpdateViewModel';

export function PluginUpdateCard({ pluginUpdates }: { pluginUpdates: PluginUpdateInfo[] }) {
	if (!pluginUpdates || !pluginUpdates.length) return null;

	const ctx = useUpdateContext();
	const isAnyUpdating = pluginUpdates.some((update) => ctx.updatingPlugins[PluginUpdateKey(update)]);

	return (
		<>
			<SettingsDialogSubHeader>{locale.settingsPanelPlugins}</SettingsDialogSubHeader>
			{pluginUpdates.length > 1 && (
				<Field className="MillenniumUpdates_UpdateAllField" label={locale.updatePanelUpdateAllPlugins} description={locale.updatePanelUpdateAllPluginsDescription}>
					{isAnyUpdating ? (
						<DialogButton className={joinClassNames(settingsClasses.SettingsDialogButton, 'MillenniumButton')} disabled={true}>
							<MillenniumIcons.LoadingSpinner />
							{locale.updatePanelIsUpdating}
						</DialogButton>
					) : (
						<IconButtonWithText name="Download" text={locale.updatePanelUpdateAll} onClick={() => StartAllPluginUpdates(ctx, pluginUpdates)} />
					)}
				</Field>
			)}
			{pluginUpdates?.map((update, index) => (
				<UpdateCard
					update={{
						name: update?.pluginInfo?.pluginJson?.common_name,
						message: update?.commitMessage,
						date: Utils.toTimeAgo(update?.pluginInfo?.commitDate),
						commit: update?.pluginInfo?.commitId,
					}}
					index={index}
					isUpdating={ctx.updatingPlugins[PluginUpdateKey(update)]}
					progress={ctx.pluginProgress[PluginUpdateKey(update)]?.progress ?? 0}
					statusText={ctx.pluginProgress[PluginUpdateKey(update)]?.statusText ?? ''}
					onUpdateClick={() => StartPluginUpdate(ctx, update)}
				/>
			))}
		</>
	);
}
