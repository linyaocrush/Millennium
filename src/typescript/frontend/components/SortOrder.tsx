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

import { Dropdown, Field } from '@steambrew/sdk';
import { locale } from '../utils/localization-manager';
import { ListSortOrder } from '../utils/list-sort';

export { ListSortOrder, sortListItems } from '../utils/list-sort';

const STORAGE_KEY_PREFIX = 'millennium-sort-order-';

/** The order last picked for the given list. It is a view preference, so it is kept in local storage and not in the config. */
export function loadSortOrder(list: string): ListSortOrder {
	try {
		const saved = localStorage.getItem(STORAGE_KEY_PREFIX + list);
		return Object.values(ListSortOrder).find((order) => order === saved) ?? ListSortOrder.Default;
	} catch {
		return ListSortOrder.Default;
	}
}

export function saveSortOrder(list: string, order: ListSortOrder) {
	try {
		localStorage.setItem(STORAGE_KEY_PREFIX + list, order);
	} catch {
		/* the order still applies until the settings are closed */
	}
}

interface SortOrderFieldProps {
	order: ListSortOrder;
	onChange: (order: ListSortOrder) => void;
}

export function SortOrderField({ order, onChange }: SortOrderFieldProps) {
	const options = [
		{ label: locale.sortOrderDefault, data: ListSortOrder.Default },
		{ label: locale.sortOrderName, data: ListSortOrder.Name },
		{ label: locale.sortOrderEnabledFirst, data: ListSortOrder.EnabledFirst },
	];

	return (
		<Field label={locale.strSortBy}>
			<Dropdown
				rgOptions={options}
				selectedOption={order}
				onChange={(option) => onChange(option.data)}
				contextMenuPositionOptions={{ bMatchWidth: false }}
				strDefaultLabel={options.find((option) => option.data === order)?.label ?? ''}
			/>
		</Field>
	);
}
