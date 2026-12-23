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
import { useEffect } from 'react';
import { MillenniumUpdates, OSType } from '../../types';
import { useUpdateContext } from './useUpdateContext';
import { backend } from '../../utils/ffi';
import { registerInstallerProgressListener, unregisterInstallerProgressListener } from '../../utils/installer-progress';

export function useMillenniumUpdateViewModel(millenniumUpdates: MillenniumUpdates) {
	const ctx = useUpdateContext();
	const available = Boolean(millenniumUpdates?.hasUpdate);
	useEffect(() => {
		if (!available || pluginSelf.platformType !== OSType.Windows) {
			return; /** no-op outside Windows */
		}

		registerInstallerProgressListener(0, ({ progress, status, isComplete }) => {
			ctx.setMillenniumUpdateProgress({ statusText: status, progress, isComplete });
		});

		const interval = setInterval(() => {
			backend.updater.hasPendingMillenniumUpdateRestart().then((result) => {
				if (result) {
					pluginSelf.millenniumUpdates.updateInProgress = true;
					ctx.setMillenniumUpdating(false);
					clearInterval(interval);
				}
			});
		}, 100);

		return () => {
			unregisterInstallerProgressListener(0);
			clearInterval(interval);
		};
	}, [available, ctx.setMillenniumUpdateProgress, ctx.setMillenniumUpdating]);

	function StartUpdateWindows() {
		updateMillennium(true);
		ctx.setMillenniumUpdating(true);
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
		isUpdating: ctx.isUpdatingMillennium,
		progress: ctx.millenniumUpdateProgress,
		disabled: pluginSelf?.millenniumUpdates?.updateInProgress,
	};
}
