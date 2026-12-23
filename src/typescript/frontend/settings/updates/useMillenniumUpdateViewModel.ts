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
import { formatString, locale } from '../../utils/localization-manager';
import { updateMillennium } from '../../utils/updateMillennium';
import { useEffect, useState } from 'react';
import { MillenniumUpdates, OSType } from '../../types';
import { Utils } from '../../utils';
import { UpdateFailure } from './tasks';
import { registerInstallerProgressListener, unregisterInstallerProgressListener } from '../../utils/installer-progress';

export function useMillenniumUpdateViewModel(millenniumUpdates: MillenniumUpdates) {
	const [isUpdating, setUpdating] = useState(Boolean(millenniumUpdates.installing));
	const [progress, setProgress] = useState({ statusText: locale.strStartingUpdater, progress: 0 });
	const available = Boolean(millenniumUpdates?.hasUpdate);
	useEffect(() => {
		if (!available || pluginSelf.platformType !== OSType.Windows) {
			return; /** no-op outside Windows */
		}

		setUpdating(Boolean(millenniumUpdates.installing));
		registerInstallerProgressListener(0, ({ progress, status, isComplete, success }) => {
			pluginSelf.millenniumUpdates.installing = !isComplete;
			pluginSelf.millenniumUpdates.updateInProgress = isComplete && success !== false;
			setUpdating(!isComplete);
			setProgress({ statusText: status, progress });
			if (isComplete && success === false) void Utils.ShowMessageBox(status, locale.toastMillenniumUpdateErrorTitle);
		});

		return () => {
			unregisterInstallerProgressListener(0);
		};
	}, [available, millenniumUpdates]);

	async function StartUpdateWindows() {
		setProgress({ statusText: locale.strStartingUpdater, progress: 0 });
		setUpdating(true);
		try {
			if (!(await updateMillennium(true))) setUpdating(false);
		} catch (error) {
			setUpdating(false);
			console.error(new UpdateFailure('UPDATE_INSTALL_FAILED', 'core', error));
			void Utils.ShowMessageBox(formatString(locale.updateFailed, 'Millennium'), locale.toastMillenniumUpdateErrorTitle);
		}
	}

	const GetManualUpdateDescription = () => {
		const tagName = millenniumUpdates?.newVersion?.tag_name ?? '';
		if (pluginSelf.platformType === OSType.Darwin) {
			return formatString(locale.millenniumUpdateMacOS, tagName);
		}

		return formatString(locale.millenniumUpdateLinux, tagName, pluginSelf.millenniumLinuxUpdateScript);
	};

	function startUpdate(showInstructions: (instructions: string) => void) {
		if (pluginSelf.platformType === OSType.Windows) StartUpdateWindows();
		else if (pluginSelf.platformType === OSType.Linux || pluginSelf.platformType === OSType.Darwin) showInstructions(GetManualUpdateDescription());
	}

	return {
		available,
		startUpdate,
		isUpdating,
		progress,
		disabled: pluginSelf?.millenniumUpdates?.updateInProgress,
	};
}
