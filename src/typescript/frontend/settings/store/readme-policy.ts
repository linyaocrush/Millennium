const IMAGE_HOSTS = new Set(['raw.githubusercontent.com', 'user-images.githubusercontent.com', 'private-user-images.githubusercontent.com', 'avatars.githubusercontent.com', 'cdn.steambrew.app', 'steambrew.app']);

export function safeExternalUrl(input: unknown, base?: string): string | undefined {
	if (typeof input !== 'string' || !input || /[\u0000-\u0020\u007f]/.test(input)) return undefined;
	try {
		const url = base ? new URL(input, base) : new URL(input);
		return url.protocol === 'https:' && !url.username && !url.password && (!url.port || url.port === '443') ? url.href : undefined;
	} catch {
		return undefined;
	}
}

export function safeImageUrl(input: unknown, base?: string): string | undefined {
	const safe = safeExternalUrl(input, base);
	if (!safe) return undefined;
	const url = new URL(safe);
	if (!IMAGE_HOSTS.has(url.hostname) || /\.svg(?:$|\?)/i.test(url.pathname)) return undefined;
	// GitHub avatars use extensionless URLs. Other hosts must identify a raster image.
	if (url.hostname !== 'avatars.githubusercontent.com' && !/\.(?:png|jpe?g|gif|webp|avif)$/i.test(url.pathname)) return undefined;
	return safe;
}

export interface ReadmeMarkdown {
	type: 'markdown';
	text: string;
}
export interface ReadmeDetails {
	type: 'details';
	summary: string;
	open: boolean;
	children: ReadmeBlock[];
}
export type ReadmeBlock = ReadmeMarkdown | ReadmeDetails;

/** Recognize only inert folding delimiters outside code fences; raw HTML remains Markdown text. */
export function parseReadmeBlocks(markdown: string): ReadmeBlock[] {
	const root: ReadmeBlock[] = [];
	const stack: { children: ReadmeBlock[]; detail?: ReadmeDetails }[] = [{ children: root }];
	let fence = '';
	const append = (line: string) => {
		const children = stack[stack.length - 1].children;
		const last = children[children.length - 1];
		if (last?.type === 'markdown') last.text += `${line}\n`;
		else children.push({ type: 'markdown', text: `${line}\n` });
	};
	for (const line of markdown.split(/\r?\n/)) {
		const delimiter = /^\s{0,3}(`{3,}|~{3,})/.exec(line)?.[1];
		if (delimiter) {
			if (!fence) fence = delimiter;
			else if (delimiter[0] === fence[0] && delimiter.length >= fence.length) fence = '';
			append(line);
			continue;
		}
		if (!fence && stack.length < 17 && /^\s*<details(?: open(?:=""|="open")?)?>\s*$/i.test(line)) {
			const detail: ReadmeDetails = { type: 'details', summary: '', open: /\sopen/i.test(line), children: [] };
			stack[stack.length - 1].children.push(detail);
			stack.push({ children: detail.children, detail });
		} else if (!fence && /^\s*<\/details>\s*$/i.test(line) && stack.length > 1) stack.pop();
		else if (!fence && stack[stack.length - 1].detail && /^\s*<summary>.*<\/summary>\s*$/i.test(line)) {
			stack[stack.length - 1].detail!.summary = line.replace(/^\s*<summary>|<\/summary>\s*$/gi, '');
		} else append(line);
	}
	return root;
}
