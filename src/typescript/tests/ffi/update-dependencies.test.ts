import { expect, test } from 'bun:test';
import { join } from 'node:path';

test('update state and commands do not import card views or the installer dialog', async () => {
	const root = join(import.meta.dir, '../../frontend/settings/updates');
	const scanner = new Bun.Transpiler({ loader: 'tsx' });
	const violations: string[] = [];
	for await (const file of new Bun.Glob('*.{ts,tsx}').scan(root)) {
		const view = file.endsWith('.tsx') && file !== 'useUpdateContext.tsx';
		for (const { path } of scanner.scanImports(await Bun.file(join(root, file)).text())) {
			if (path.endsWith('/general/Installer') || (!view && /^\.\/(?:.*Cards?|index)$/.test(path)) || (view && path.endsWith('/ffi'))) {
				violations.push(`${file} -> ${path}`);
			}
		}
	}
	expect(violations).toEqual([]);
});

test('release and plugin crates share version rules without depending on each other', async () => {
	const root = process.env.MILLENNIUM_SOURCE_DIR ? join(process.env.MILLENNIUM_SOURCE_DIR, 'src/rust') : join(import.meta.dir, '../../../rust');
	for (const name of ['m-semver', 'plugin-resolver-rs', 'update-release-rs']) {
		const manifest = Bun.TOML.parse(await Bun.file(join(root, name, 'Cargo.toml')).text());
		const deps = Object.keys(manifest.dependencies as object);
		expect(deps).not.toContain('plugin-resolver-rs');
		expect(deps).not.toContain('update-release-rs');
		if (name !== 'm-semver') expect(deps).toContain('m-semver');
	}
});
