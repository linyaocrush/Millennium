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

import { SettingsDialogSubHeader } from '../../components/SteamComponents';
import { UpdateCard } from './UpdateCard';
import type { UpdateItemType } from './model';
import { locale } from '../../utils/localization-manager';
import { useUpdateContext } from './useUpdateContext';
import { StartThemeUpdate } from './themeUpdateViewModel';

export function ThemeUpdateCard({ themeUpdates }: { themeUpdates: UpdateItemType[] }) {
	if (!themeUpdates || !themeUpdates.length) return null;

	const ctx = useUpdateContext();

	return (
		<>
			<SettingsDialogSubHeader>{locale.settingsPanelThemes}</SettingsDialogSubHeader>
			{themeUpdates?.map((update: UpdateItemType, index: number) => (
				<UpdateCard
					update={update}
					index={index}
					isUpdating={ctx.updatingThemes[update.native]}
					progress={ctx.themeProgress[update.native]?.progress ?? 0}
					statusText={ctx.themeProgress[update.native]?.statusText ?? ''}
					onUpdateClick={() => StartThemeUpdate(ctx, update)}
				/>
			))}
		</>
	);
}
