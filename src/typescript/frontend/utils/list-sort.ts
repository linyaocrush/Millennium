export enum ListSortOrder {
	Default = 'default',
	Name = 'name',
	EnabledFirst = 'enabled',
}

// Reuse the locale's collation tables for every comparison in a sort.
const nameCollator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/** Returns a sorted copy without changing the backend's item order. */
export function sortListItems<T>(items: T[], order: ListSortOrder, getName: (item: T) => string, isEnabled: (item: T) => boolean): T[] {
	const byName = (a: T, b: T) => nameCollator.compare(getName(a), getName(b));

	switch (order) {
		case ListSortOrder.Name:
			return [...items].sort(byName);
		case ListSortOrder.EnabledFirst:
			return [...items].sort((a, b) => Number(isEnabled(b)) - Number(isEnabled(a)) || byName(a, b));
		default:
			return [...items];
	}
}
