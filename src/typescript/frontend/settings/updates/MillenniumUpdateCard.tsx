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

import { ConfirmModal, pluginSelf, showModal } from '@steambrew/sdk';
import { Utils } from '../../utils';
import { formatString, locale } from '../../utils/localization-manager';
import { UpdateCard } from './UpdateCard';
import { SettingsDialogSubHeader } from '../../components/SteamComponents';
import type { MillenniumUpdates } from '../../types';
import Markdown from 'markdown-to-jsx';
import { useMillenniumUpdateViewModel } from './useMillenniumUpdateViewModel';

export const MillenniumUpdateCard = ({ millenniumUpdates }: { millenniumUpdates: MillenniumUpdates }) => {
	const vm = useMillenniumUpdateViewModel(millenniumUpdates);
	if (!vm.available) return null;

	const showInstructions = (instructions: string) => {
		showModal(
			<ConfirmModal strTitle={locale.strUpdateMillennium} strDescription={<Markdown>{instructions}</Markdown>} bAlertDialog={true} />,
			pluginSelf.mainWindow,
			{ bNeverPopOut: false },
		);
	};

	return (
		<>
			<SettingsDialogSubHeader>{locale.strMillennium}</SettingsDialogSubHeader>
			<UpdateCard
				update={{
					name: `Millennium@${millenniumUpdates?.newVersion?.tag_name}`,
					message: millenniumUpdates?.newVersion?.body ?? '',
					date: Utils.toTimeAgo(millenniumUpdates?.newVersion?.published_at ?? ''),
					commit: millenniumUpdates?.newVersion?.html_url ?? '',
				}}
				index={0}
				isUpdating={vm.isUpdating}
				progress={vm.progress.progress}
				statusText={vm.progress.statusText}
				onUpdateClick={() => vm.startUpdate(showInstructions)}
				toolTipText={formatString(locale.updatePanelUpdateMillenniumTo, millenniumUpdates?.newVersion?.tag_name ?? '')}
				disabled={vm.disabled}
				downloadSize={millenniumUpdates?.platformRelease?.size}
			/>
		</>
	);
};
