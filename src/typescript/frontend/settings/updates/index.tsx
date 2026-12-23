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

import { recheckAll } from './updateStore';
import React, { useState } from 'react';
import { DialogButton, DialogControlsSection, IconsModule, joinClassNames, SteamSpinner } from '@steambrew/sdk';
import { MillenniumUpdateCard } from './MillenniumUpdateCard';
import { ThemeUpdateCard } from './ThemeUpdateCards';
import { useUpdateContext } from './useUpdateContext';
import { PluginUpdateCard } from './PluginUpdateCards';
import { locale } from '../../utils/localization-manager';
import { Placeholder } from '../../components/Placeholder';
import { settingsClasses } from '../../utils/classes';
import { MillenniumIcons } from '../../components/Icons';
import { MillenniumUpdates, PluginUpdateInfo } from '../../types';
import type { UpdateItemType } from './model';

interface UpdateProps {
	themeUpdates: UpdateItemType[];
	pluginUpdates: PluginUpdateInfo[];
	millenniumUpdates?: MillenniumUpdates;
}

const RenderAvailableUpdates: React.FC<UpdateProps> = ({ millenniumUpdates, themeUpdates, pluginUpdates }) => {
	return (
		<DialogControlsSection>
			{millenniumUpdates && <MillenniumUpdateCard millenniumUpdates={millenniumUpdates} />}
			<ThemeUpdateCard themeUpdates={themeUpdates} />
			<PluginUpdateCard pluginUpdates={pluginUpdates} />
		</DialogControlsSection>
	);
};

const UpdatesViewModal: React.FC = () => {
	const { millenniumUpdates, themeUpdates, pluginUpdates, updateErrorMessage, hasUpdateError, hasReceivedUpdates, hasAnyUpdates } = useUpdateContext();
	const [isRechecking, setIsRechecking] = useState(false);

	const handleRecheck = async () => {
		setIsRechecking(true);
		try {
			await recheckAll();
		} finally {
			setIsRechecking(false);
		}
	};

	const errorNotice = hasUpdateError && (
		<Placeholder icon={<IconsModule.ExclamationPoint />} header={locale.updatePanelErrorHeader} body={locale.updatePanelErrorBody + updateErrorMessage}>
			<DialogButton
				className={joinClassNames(settingsClasses.SettingsDialogButton, 'MillenniumUpdates_CheckForUpdates')}
				onClick={handleRecheck}
				disabled={isRechecking}
			>
				{locale.updatePanelErrorButton}
			</DialogButton>
		</Placeholder>
	);
	if (hasUpdateError && !hasAnyUpdates()) return errorNotice;

	if (!hasReceivedUpdates) return <SteamSpinner background="transparent" />;
	if (!hasAnyUpdates()) {
		return (
			<Placeholder icon={<IconsModule.Checkmark />} header={locale.updatePanelNoUpdatesFoundHeader} body={locale.updatePanelNoUpdatesFound}>
				<DialogButton
					className={joinClassNames(settingsClasses.SettingsDialogButton, 'MillenniumUpdates_CheckForUpdates')}
					onClick={handleRecheck}
					disabled={isRechecking}
				>
					{isRechecking && <MillenniumIcons.LoadingSpinner />}
					{locale.updatePanelCheckForUpdates}
				</DialogButton>
			</Placeholder>
		);
	}

	return (
		<>
			{errorNotice}
			<RenderAvailableUpdates
				millenniumUpdates={millenniumUpdates}
				themeUpdates={themeUpdates ?? []}
				pluginUpdates={pluginUpdates?.filter((update) => update?.hasUpdate) ?? []}
			/>
		</>
	);
};

export { UpdatesViewModal };
