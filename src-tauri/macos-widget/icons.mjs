// Writes the app's own icons as SVG files for the widget, which can't use React:
//   node icons.mjs <output folder>
// Rendering the same components keeps the two from drifting apart.

import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

const out = resolve(process.argv[2]);
mkdirSync(out, { recursive: true });

const vite = await createServer({
  root: resolve(import.meta.dirname, "../.."),
  server: { middlewareMode: true, hmr: false, ws: false },
  appType: "custom",
  logLevel: "error",
});
try {
  const { IDENTITY_ICON_KEYS, IdentityIcon } = await vite.ssrLoadModule("@/components/shared/identityIcons");
  const { IcCheck, IcSync } = await vite.ssrLoadModule("@/components/shared/icons");

  const icons = {
    ...Object.fromEntries(IDENTITY_ICON_KEYS.map((icon) => [icon, createElement(IdentityIcon, { icon })])),
    "ui-check": createElement(IcCheck, { sw: 2.4 }),
    "ui-sync": createElement(IcSync, { sw: 2.4 }),
  };
  for (const [name, icon] of Object.entries(icons)) {
    // The widget picks the colour; it only needs the shape.
    let svg = renderToStaticMarkup(icon).replaceAll("currentColor", "#000");
    // Optional inside a page, required in a file.
    if (!svg.includes("xmlns=")) svg = svg.replace("<svg", '<svg xmlns="http://www.w3.org/2000/svg"');
    writeFileSync(join(out, `${name}.svg`), svg);
  }
} finally {
  await vite.close();
}
