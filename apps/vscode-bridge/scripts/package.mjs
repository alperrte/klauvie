// Puts the built extension into klauvie-bridge-<version>.vsix, the file `code --install-extension`
// takes: a ZIP with a manifest. It goes to dist/ or to the folder given as the argument: Klauvie
// installs the file that lies next to its own program. The extension has no dependencies, so the
// package contains nothing but Klauvie's own code and its licence.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateRawSync } from 'node:zlib';

const {
  scripts: _s,
  devDependencies: _d,
  ...manifest
} = JSON.parse(readFileSync('package.json', 'utf8'));
const files = {
  '[Content_Types].xml': `<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".json" ContentType="application/json"/><Default Extension=".js" ContentType="application/javascript"/><Default Extension=".txt" ContentType="text/plain"/><Default Extension=".vsixmanifest" ContentType="text/xml"/></Types>`,
  'extension.vsixmanifest': `<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
<Metadata><Identity Language="en-US" Id="${manifest.name}" Version="${manifest.version}" Publisher="${manifest.publisher}"/><DisplayName>${manifest.displayName}</DisplayName><Description xml:space="preserve">${manifest.description}</Description><Categories>${manifest.categories.join()}</Categories><Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="${manifest.engines.vscode}"/><Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="${manifest.extensionKind.join()}"/></Properties></Metadata>
<Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/>
<Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets>
</PackageManifest>`,
  'extension/package.json': JSON.stringify(manifest, null, 2),
  'extension/dist/extension.js': readFileSync('dist/extension.js'),
  'extension/LICENSE.txt': readFileSync('../../LICENSE', 'utf8').replaceAll('\r\n', '\n'),
};

const bodies = [];
const directory = [];
let offset = 0;
for (const [name, content] of Object.entries(files)) {
  const data = Buffer.from(content);
  const packed = deflateRawSync(data);
  const path = Buffer.from(name);
  // Shared by the local header and the directory entry: version 2.0, UTF-8 names, deflate, and
  // 1 January 1980 as the time, so the same build gives the same file.
  const fields = Buffer.alloc(26);
  fields.writeUInt16LE(20, 0);
  fields.writeUInt16LE(0x0800, 2);
  fields.writeUInt16LE(8, 4);
  fields.writeUInt16LE(0x0021, 8);
  fields.writeUInt32LE(crc32(data), 10);
  fields.writeUInt32LE(packed.length, 14);
  fields.writeUInt32LE(data.length, 18);
  fields.writeUInt16LE(path.length, 22);
  const place = Buffer.alloc(14);
  place.writeUInt32LE(offset, 10);
  bodies.push(Buffer.from('PK\x03\x04'), fields, path, packed);
  directory.push(Buffer.from('PK\x01\x02\x14\x00'), fields, place, path);
  offset += 30 + path.length + packed.length;
}
const end = Buffer.alloc(22);
end.write('PK\x05\x06');
end.writeUInt16LE(Object.keys(files).length, 8);
end.writeUInt16LE(Object.keys(files).length, 10);
end.writeUInt32LE(Buffer.concat(directory).length, 12);
end.writeUInt32LE(offset, 16);
const file = join(process.argv[2] ?? 'dist', `${manifest.name}-${manifest.version}.vsix`);
writeFileSync(file, Buffer.concat([...bodies, ...directory, end]));
console.log(file);
