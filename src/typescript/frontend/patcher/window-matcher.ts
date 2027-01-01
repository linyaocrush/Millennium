const patterns = new Map<string, RegExp>();
const MAX_CACHED_PATTERNS = 512;

export function classListMatch(classList: string[], affectee: string): boolean {
	return classList.some((className) => className.includes(affectee));
}

/** A theme's window rules are reused for every popup; compile each rule once. */
export function matchesWindow(pattern: string, title: string, classList: string[]): boolean {
	let regex = patterns.get(pattern);
	if (!regex) {
		regex = new RegExp(pattern);
		if (patterns.size < MAX_CACHED_PATTERNS) patterns.set(pattern, regex);
	}
	return regex.test(title) || classListMatch(classList, pattern);
}
