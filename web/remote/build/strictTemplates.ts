import { NodeTypes, type NodeTransform } from "@vue/compiler-dom";

const FIXED_STYLE = /^style\s*=/i;
const RAW_HTML = /^(v-html|((v-bind)?[:.])?(innerHTML|outerHTML|srcdoc)\b)/i;

/** Fails the build on templates with raw HTML or a fixed style attribute. */
export const strictTemplates: NodeTransform = (node) => {
  if (node.type !== NodeTypes.ELEMENT) {
    return;
  }

  for (const { loc } of node.props) {
    if (FIXED_STYLE.test(loc.source)) {
      throw new SyntaxError(`Fixed style attribute on <${node.tag}>. Use a class.`);
    }

    if (RAW_HTML.test(loc.source)) {
      throw new SyntaxError(`Raw HTML on <${node.tag}>. Use text.`);
    }
  }
};
