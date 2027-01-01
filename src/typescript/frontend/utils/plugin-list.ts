/** Keep the backend indices used by checkbox state without copying the growing result. */
export function enabledPluginIndices(plugins: readonly { enabled: boolean }[]): Record<number, boolean> {
	const checkedItems: Record<number, boolean> = {};
	for (let index = 0; index < plugins.length; index++) {
		if (plugins[index].enabled) checkedItems[index] = true;
	}
	return checkedItems;
}
