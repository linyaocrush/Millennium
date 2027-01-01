const alignItemsDefault = /\.alignItems\s*\?\?\s*["']left["']/;
const spacingDefault = /\.spacing\s*\?\?\s*["']standard["']/;
const itemMaxSizeDefault = /\.itemMaxSize\s*\?\?\s*["']gamepad["']/;

export function isControlsListSource(source: string): boolean {
	if (source.includes('().ControlsListChild') && source.includes('().ControlsListOuterPanel')) return true;

	// ESM Steam builds inline the CSS hashes, so identify the native list's layout and navigation instead.
	return (
		alignItemsDefault.test(source) &&
		spacingDefault.test(source) &&
		itemMaxSizeDefault.test(source) &&
		source.includes('navEntryPreferPosition:') &&
		source.includes('.PREFERRED_CHILD') &&
		source.includes('.Children.map(')
	);
}
