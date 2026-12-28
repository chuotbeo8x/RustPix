// Turns a cleaned SVG into code that can be pasted into a page or a React project.

const SVG_NS = "http://www.w3.org/2000/svg";

/** Parses SVG text. Returns null when the text is not well-formed. */
export function parseSvg(svg) {
  const doc = new DOMParser().parseFromString(svg, "image/svg+xml");
  const root = doc.documentElement;
  if (doc.querySelector("parsererror") || root?.namespaceURI !== SVG_NS || root.localName !== "svg") {
    return null;
  }
  return root;
}

function baseName(fileName) {
  return String(fileName || "")
    .replace(/\.svg$/i, "")
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[đĐ]/g, "d");
}

export function componentName(fileName) {
  const name = baseName(fileName)
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean)
    .map((w) => w[0].toUpperCase() + w.slice(1))
    .join("");
  if (!name) return "SvgIcon";
  return /^\d/.test(name) ? `Icon${name}` : name;
}

/** Shortened ids such as "a" repeat between files, so each icon gets its own prefix. */
function prefixIds(root, fileName) {
  const all = [root, ...root.querySelectorAll("*")];
  const slug = baseName(fileName).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  const prefix = `${/^[a-z]/.test(slug) ? slug : `icon-${slug}`}-`;
  const ids = new Map(all.filter((el) => el.id).map((el) => [el.id, prefix + el.id]));
  if (ids.size === 0) return;

  const swap = (id) => ids.get(id) ?? id;
  const swapUrls = (text) =>
    text.replace(/url\(\s*(["']?)#([^"')]+)\1\s*\)/g, (_, q, id) => `url(${q}#${swap(id)}${q})`);

  for (const el of all) {
    for (const attr of [...el.attributes]) {
      let value = attr.value;
      if (attr.name === "id") value = swap(value);
      else if (attr.localName === "href" && value.startsWith("#")) value = `#${swap(value.slice(1))}`;
      else if (attr.name === "aria-labelledby" || attr.name === "aria-describedby") {
        value = value.split(/\s+/).map(swap).join(" ");
      } else if (attr.name === "begin" || attr.name === "end") {
        value = value.replace(/([\w-]+)(?=\.[a-z])/gi, swap);
      } else value = swapUrls(value);
      if (value !== attr.value) attr.value = value;
    }
    if (el.localName === "style") {
      // Only the part before "{" can hold id selectors; "#fff" inside a rule is a color.
      el.textContent = swapUrls(el.textContent).replace(/[^{}]+(?=\{)/g, (selector) =>
        selector.replace(/#([\w-]+)/g, (_, id) => `#${swap(id)}`),
      );
    }
  }
}

export function toHtmlSnippet(svg, fileName) {
  const root = parseSvg(svg);
  if (!root) return "";
  prefixIds(root, fileName);
  return new XMLSerializer()
    .serializeToString(root)
    .replace(/\sxmlns(:xlink)?="[^"]*"/g, "")
    .replace(/\sxlink:href=/g, " href=");
}

const JSX_ATTR_NAMES = {
  class: "className",
  tabindex: "tabIndex",
  "xlink:href": "href",
  "xml:space": "xmlSpace",
  "xml:lang": "xmlLang",
};

function camelCase(name) {
  return name.replace(/-([a-z0-9])/g, (_, c) => c.toUpperCase());
}

function jsxAttrName(name) {
  if (JSX_ATTR_NAMES[name]) return JSX_ATTR_NAMES[name];
  if (name.includes(":") || name === "xmlns") return null;
  if (name.startsWith("data-") || name.startsWith("aria-")) return name;
  return camelCase(name);
}

function jsxStyle(css) {
  const entries = [];
  // Split on ";" outside quotes and parentheses, so data: images stay in one piece.
  for (const decl of css.match(/(?:"[^"]*"|'[^']*'|\([^)]*\)|[^;])+/g) || []) {
    const at = decl.indexOf(":");
    if (at < 1) continue;
    const prop = decl.slice(0, at).trim();
    const value = decl.slice(at + 1).trim();
    const key = prop.startsWith("--") ? prop : camelCase(prop.toLowerCase());
    entries.push(`${JSON.stringify(key)}: ${JSON.stringify(value)}`);
  }
  return `{{ ${entries.join(", ")} }}`;
}

function jsxAttrs(el) {
  const out = [];
  for (const attr of el.attributes) {
    const name = jsxAttrName(attr.name);
    if (!name || (name === "href" && attr.name !== "href" && el.hasAttribute("href"))) continue;
    if (name === "style") out.push(`style=${jsxStyle(attr.value)}`);
    else if (/["&{}<>\\\n]/.test(attr.value)) out.push(`${name}={${JSON.stringify(attr.value)}}`);
    else out.push(`${name}="${attr.value}"`);
  }
  return out;
}

function jsxNode(node, indent, extra = []) {
  const pad = "  ".repeat(indent);
  if (node.nodeType === Node.TEXT_NODE || node.nodeType === Node.CDATA_SECTION_NODE) {
    return node.data ? `${pad}{${JSON.stringify(node.data)}}\n` : "";
  }
  // React cannot render prefixed elements such as rdf:RDF.
  if (node.nodeType !== Node.ELEMENT_NODE || node.prefix || node.localName === "metadata") return "";
  const open = [node.localName, ...jsxAttrs(node), ...extra].join(" ");
  const inner = [...node.childNodes].map((c) => jsxNode(c, indent + 1)).join("");
  return inner ? `${pad}<${open}>\n${inner}${pad}</${node.localName}>\n` : `${pad}<${open} />\n`;
}

export function toReactSnippet(svg, fileName) {
  const root = parseSvg(svg);
  if (!root) return "";
  prefixIds(root, fileName);
  const markup = jsxNode(root, 2, [`{...props}`]);
  return `export default function ${componentName(fileName)}(props) {\n  return (\n${markup}  );\n}\n`;
}
