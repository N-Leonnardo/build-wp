import Form from './components/Form.jsx';

// Plugin markup inside stored HTML that becomes a live component. Each entry: a CSS selector for
// the original markup, the component, and its props read from the element. Add the site's own
// (sliders, tabs, maps…) here.
export const islands = [
  // Contact Form 7: <div class="wpcf7" data-wpcf7-id="12">…</div>
  { selector: '.wpcf7[data-wpcf7-id]', component: Form, props: (el) => ({ formKey: el.dataset.wpcf7Id }) },
  // Gravity Forms: <div class="gform_wrapper" id="gform_wrapper_3">…</div>
  { selector: '.gform_wrapper[id^="gform_wrapper_"]', component: Form, props: (el) => ({ formKey: el.id.replace('gform_wrapper_', '') }) },
  // Anything the builder marks: <div data-bwp-component="form" data-key="contact"></div>
  { selector: '[data-bwp-component="form"]', component: Form, props: (el) => ({ formKey: el.dataset.key }) },
];
