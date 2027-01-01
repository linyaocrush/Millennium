import { expect, test } from 'bun:test';
import { normalizeReadmeImages, parseReadmeBlocks, safeExternalUrl, safeImageUrl } from '../../frontend/settings/store/readme-policy';

test('README links resolve relative HTTPS paths and reject active or local protocols', () => {
	expect(safeExternalUrl('../docs/guide.md', 'https://github.com/owner/repo/blob/main/README.md')).toBe('https://github.com/owner/repo/blob/docs/guide.md');
	for (const url of [
		'javascript:alert(1)',
		'data:text/html,hello',
		'file:///C:/secret',
		'http://example.com',
		'https://user:password@example.com',
		'https://example.com:444/',
		'https://exa\nmple.com',
	])
		expect(safeExternalUrl(url)).toBeUndefined();
});

test('README images only load raster images from allowed HTTPS sources with no credentials', () => {
	expect(safeImageUrl('./preview.png', 'https://raw.githubusercontent.com/owner/repo/main/README.md')).toBe('https://raw.githubusercontent.com/owner/repo/main/preview.png');
	expect(safeImageUrl('https://avatars.githubusercontent.com/u/123?v=4')).toBeDefined();
	for (const url of [
		'https://attacker.example/tracker.png',
		'https://raw.githubusercontent.com.attacker.example/test.png',
		'https://raw.githubusercontent.com/o/r/main/test.svg',
		'https://raw.githubusercontent.com/o/r/main/test.html',
		'data:image/png;base64,AA==',
	])
		expect(safeImageUrl(url)).toBeUndefined();
});

test('inert folding sections support nested content without accepting HTML attributes', () => {
	const result = parseReadmeBlocks(
		'# Heading\n<details>\n<summary>More <b>text</b></summary>\n| A | B |\n| - | - |\n<details open>\n<summary>Nested</summary>\n- one\n  - two\n</details>\n</details>',
	);
	expect(result[1]).toMatchObject({
		type: 'details',
		summary: 'More <b>text</b>',
		open: false,
		children: [
			{ type: 'markdown', text: '| A | B |\n| - | - |\n' },
			{ type: 'details', summary: 'Nested', open: true },
		],
	});
	expect(parseReadmeBlocks('<details onclick="alert(1)">\n<script>alert(1)</script>')[0]).toMatchObject({ type: 'markdown' });
});

test('HTML inside code fences stays code and does not create folding controls', () => {
	const input = '```html\n<details>\n<summary>Code</summary>\n</details>\n```';
	expect(parseReadmeBlocks(input)).toEqual([{ type: 'markdown', text: `${input}\n` }]);
});

test('unbalanced folding tags are bounded and do not drop content', () => {
	const result = parseReadmeBlocks('<details>\n<summary>Open</summary>\ntext');
	expect(result).toEqual([{ type: 'details', summary: 'Open', open: false, children: [{ type: 'markdown', text: 'text\n' }] }]);
});

test('raw README image tokens become safe Markdown images without carrying HTML attributes', () => {
	const source =
		'<img src="https://raw.githubusercontent.com/owner/repo/main/preview.png" width="711px" height="200" style="position:fixed" onerror="alert(1)" alt="Preview" />';
	expect(normalizeReadmeImages(source)).toBe('![Preview](https://raw.githubusercontent.com/owner/repo/main/preview.png)');
	expect(normalizeReadmeImages("<img alt='A [preview]' src='./preview.png?x=1&amp;y=2'>", 'https://raw.githubusercontent.com/owner/repo/main/README.md')).toBe(
		'![A \\[preview\\]](https://raw.githubusercontent.com/owner/repo/main/preview.png?x=1&y=2)',
	);
});

test('raw image conversion respects fenced and inline code, including code spans across lines', () => {
	const image = '<img src="https://raw.githubusercontent.com/o/r/main/a.png">';
	const input = `\`${image}\`\n\`\`\`html\n${image}\n\`\`\`\n\`code\n${image}\n\``;
	expect(normalizeReadmeImages(input)).toBe(input);
	expect(normalizeReadmeImages(`\`\`code \` ${image}\`\` ${image}`)).toEndWith(' ![](https://raw.githubusercontent.com/o/r/main/a.png)');
});

test('unsafe or ambiguous raw image sources remain inert text', () => {
	for (const image of [
		'<img src="javascript:alert(1)">',
		'<img src="https://attacker.example/pixel.png">',
		'<img src="https://raw.githubusercontent.com/o/r/main/a.svg">',
		'<img src="https://raw.githubusercontent.com/o/r/main/a.png" src="https://attacker.example/a.png">',
	])
		expect(normalizeReadmeImages(image)).toBe(image);
});
