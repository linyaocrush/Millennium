import { expect, test } from 'bun:test';
import { matchesWindow } from '../../frontend/patcher/window-matcher';
import { enabledPluginIndices } from '../../frontend/utils/plugin-list';

test('theme rules keep title regex and class substring matching across repeated windows', () => {
	const cases = [
		{ pattern: '^Steam$', title: 'Steam', classes: [], matches: true },
		{ pattern: '^Steam$', title: 'Steam Settings', classes: [], matches: false },
		{ pattern: 'Chat.*Window', title: 'Chat - Test Window', classes: [], matches: true },
		{ pattern: '.friends', title: 'Other', classes: ['.friendslist'], matches: true },
		{ pattern: '^Steam Games List$', title: 'Steam Games List', classes: [], matches: true },
		{ pattern: '游戏', title: '游戏', classes: [], matches: true },
	];
	for (let pass = 0; pass < 3; pass++) {
		for (const item of cases) expect(matchesWindow(item.pattern, item.title, item.classes)).toBe(item.matches);
	}
});

test('the pattern cache does not restrict how many distinct rules can match', () => {
	for (let index = 0; index < 600; index++) {
		const title = 'popup ' + index;
		expect(matchesWindow('^popup ' + index + '$', title, [])).toBe(true);
	}
});

test('invalid theme regex keeps its normal error behavior', () => {
	expect(() => matchesWindow('[', 'Steam', [])).toThrow(SyntaxError);
});

test('enabled checkbox indices preserve original indices and ignore disabled plugins', () => {
	expect(enabledPluginIndices([])).toEqual({});
	expect(enabledPluginIndices([{ enabled: false }, { enabled: true }, { enabled: false }, { enabled: true }])).toEqual({ 1: true, 3: true });
});
