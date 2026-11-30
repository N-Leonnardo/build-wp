// The resolver: one address in, the template WordPress would have used and the content it shows
// out. The client lazily loads the template's code by name, falling back through the same
// hierarchy WordPress uses (single-product → single → singular → index).
import { Comment, Content, Media, Term } from '../models/index.js';
import { allowsPage, readPageScope } from './pageScope.js';
import { normalisePath, pathVariants, splitPage } from './permalinks.js';
import { schema, settings, taxonomyOf } from './schema.js';

const VISIBLE = { status: 'publish' };

/// What the template hierarchy falls back through for a template name.
export function fallbacks(template) {
  const chain = [template];
  const add = (...names) => names.forEach((n) => !chain.includes(n) && chain.push(n));
  if (template.startsWith('single-')) add('single', 'singular');
  else if (template.startsWith('page-template-')) add('page', 'singular');
  else if (template === 'front-page') add('page', 'singular');
  else if (template === 'page') add('singular');
  else if (template.startsWith('archive-')) add('archive');
  else if (template.startsWith('taxonomy-')) add('taxonomy', 'archive');
  else if (['category', 'tag', 'author', 'date', 'taxonomy'].includes(template)) add('archive');
  else if (template === 'home') add('archive');
  add('index');
  return chain;
}

/// A page-template key as WordPress prints it in the body class (templates/landing.php → templateslanding).
export function templateKey(file) {
  return String(file ?? '')
    .replace(/\./g, '-')
    .replace(/[^A-Za-z0-9_-]/g, '')
    .replace(/-php$/, '');
}

async function mediaOf(id) {
  if (!id) return null;
  return Media.findById(id, { url: 1, alt: 1, width: 1, height: 1, sizes: 1, caption: 1, title: 1, mimeType: 1 }).lean();
}

/// One item as templates see it.
export async function present(doc, { withComments = false } = {}) {
  if (!doc) return null;
  const [featured, terms] = await Promise.all([mediaOf(doc.featuredMedia), Term.find({ _id: { $in: doc.terms ?? [] } }, { name: 1, slug: 1, taxonomy: 1, path: 1 }).lean()]);
  const out = {
    id: String(doc._id),
    wpId: doc.wpId ?? null,
    type: doc.type,
    title: doc.title,
    slug: doc.slug,
    path: doc.path,
    content: doc.content,
    excerpt: doc.excerpt,
    template: doc.template,
    fields: doc.fields ?? {},
    featuredMedia: featured,
    terms,
    authorName: doc.authorName,
    authorSlug: doc.authorSlug,
    publishedAt: doc.publishedAt,
    updatedAt: doc.updatedAt,
    commentStatus: doc.commentStatus,
    menuOrder: doc.menuOrder,
    parent: doc.parent ? String(doc.parent) : null,
    seo: doc.seo ?? {},
  };
  if (withComments) {
    out.comments = await Comment.find({ post: doc._id, status: 'approved' }, { authorName: 1, authorUrl: 1, content: 1, parent: 1, createdAt: 1 }).sort({ createdAt: 1 }).lean();
  }
  return out;
}

async function list(filter, { page, perPage, sort = { publishedAt: -1, _id: -1 } }) {
  const query = { ...VISIBLE, visibility: 'public', ...filter };
  const [total, docs] = await Promise.all([Content.countDocuments(query), Content.find(query).sort(sort).skip((page - 1) * perPage).limit(perPage).lean()]);
  return { items: await Promise.all(docs.map((d) => present(d))), pagination: { page, perPage, total, pages: Math.max(1, Math.ceil(total / perPage)) } };
}

function bodyClass(parts, user) {
  return [...parts, user ? 'logged-in' : ''].filter(Boolean).join(' ');
}

function pageNotFound(rawPath, user) {
  return { status: 404, template: '404', fallbacks: fallbacks('404'), title: 'Page not found', bodyClass: bodyClass(['error404'], user), data: { path: normalisePath(rawPath) } };
}

/// Resolve an address. `query` is the rest of the query string (s, p, page_id, preview).
export async function resolve(rawPath, query = {}, user = null) {
  // The client sends pathname and query separately; direct callers may supply a full address.
  const [pathname, ...searchParts] = String(rawPath).split('?');
  rawPath = pathname;
  query = { ...Object.fromEntries(new URLSearchParams(searchParts.join('?'))), ...query };
  const scope = readPageScope();
  const site = await settings();
  const perPage = site.postsPerPage;
  const { path, page: pageFromPath } = splitPage(rawPath);
  const page = Math.max(1, Number(query.paged ?? query.page ?? pageFromPath) || 1);
  const preview = Boolean(user && ['admin', 'editor', 'author'].includes(user.role) && query.preview);
  const status = preview ? { $in: ['publish', 'draft', 'pending', 'private', 'future'] } : 'publish';

  // Search.
  if (typeof query.s === 'string') {
    const term = query.s.slice(0, 200);
    const filter = term.trim() ? { $text: { $search: term } } : { _id: null };
    const result = await list(filter, { page, perPage, sort: term.trim() ? { score: { $meta: 'textScore' } } : undefined });
    return { status: 200, template: 'search', fallbacks: fallbacks('search'), title: `Search results for “${term}”`, bodyClass: bodyClass(['search', result.items.length ? 'search-results' : 'search-no-results'], user), data: { query: term, ...result } };
  }

  // Plain permalinks (?p=12, ?page_id=3).
  const plainId = Number(query.p ?? query.page_id);
  let doc = null;
  if (plainId) doc = await Content.findOne({ wpId: plainId, status }).lean();

  // The front page.
  if (!doc && path === '/') {
    if (site.showOnFront === 'page' && site.pageOnFront) {
      doc = await Content.findOne({ type: 'page', wpId: Number(site.pageOnFront), status }).lean();
      doc ??= await Content.findOne({ type: 'page', _id: String(site.pageOnFront).match(/^[a-f0-9]{24}$/) ? site.pageOnFront : null, status }).lean();
    }
    if (!doc) {
      if (!allowsPage(scope, rawPath, query)) return pageNotFound(rawPath, user);
      const result = await list({ type: 'post' }, { page, perPage });
      return { status: 200, template: 'home', fallbacks: fallbacks('home'), title: site.title, bodyClass: bodyClass(['home', 'blog'], user), data: result };
    }
  }

  doc ??= await Content.findOne({ path: { $in: pathVariants(path) }, status }).lean();
  if (doc) {
    if (doc.type === 'page' && !allowsPage(scope, rawPath, query)) return pageNotFound(rawPath, user);
    if (doc.visibility === 'members' && !user) {
      return { status: 403, template: 'login-required', fallbacks: fallbacks('login-required'), title: doc.title, bodyClass: bodyClass(['login-required'], user), data: { title: doc.title } };
    }
    const isFront = path === '/' || (site.pageOnFront && Number(site.pageOnFront) === doc.wpId && doc.type === 'page');
    // The posts page lists the posts.
    if (doc.type === 'page' && site.pageForPosts && (Number(site.pageForPosts) === doc.wpId || String(site.pageForPosts) === String(doc._id))) {
      const result = await list({ type: 'post' }, { page, perPage });
      return { status: 200, template: 'home', fallbacks: fallbacks('home'), title: doc.title, bodyClass: bodyClass(['blog'], user), data: { page: await present(doc), ...result } };
    }
    let template;
    let classes;
    if (doc.type === 'page') {
      const key = templateKey(doc.template);
      template = isFront ? 'front-page' : key ? `page-template-${key}` : 'page';
      classes = [isFront ? 'home' : '', 'page', `page-id-${doc.wpId ?? doc._id}`, key ? `page-template page-template-${key}-php` : 'page-template-default'];
      if (isFront && key) template = 'front-page';
    } else {
      template = `single-${doc.type}`;
      classes = ['single', `single-${doc.type}`, `postid-${doc.wpId ?? doc._id}`];
    }
    if (doc.builder === 'elementor') classes.push('elementor-default', 'elementor-page', `elementor-page-${doc.wpId ?? ''}`);
    const data = await present(doc, { withComments: doc.commentStatus === 'open' || schema().features.comments });
    return { status: 200, template, fallbacks: isFront && templateKey(doc.template) ? ['front-page', `page-template-${templateKey(doc.template)}`, ...fallbacks('page')] : fallbacks(template), title: doc.seo?.title || doc.title, description: doc.seo?.description ?? '', bodyClass: bodyClass(classes, user), data };
  }

  // A term's archive.
  const term = await Term.findOne({ path: { $in: pathVariants(path) } }).lean();
  if (term) {
    const tax = term.taxonomy;
    const template = tax === 'category' ? 'category' : tax === 'post_tag' ? 'tag' : `taxonomy-${tax}`;
    const children = await Term.find({ parent: term._id }, { _id: 1 }).lean();
    const result = await list({ terms: { $in: [term._id, ...children.map((c) => c._id)] } }, { page, perPage });
    const classes = tax === 'category' ? ['archive', 'category', `category-${term.slug}`, `category-${term.wpId ?? ''}`] : tax === 'post_tag' ? ['archive', 'tag', `tag-${term.slug}`, `tag-${term.wpId ?? ''}`] : ['archive', `tax-${tax}`, `term-${term.slug}`, `term-${term.wpId ?? ''}`];
    return { status: 200, template, fallbacks: fallbacks(template), title: term.name, bodyClass: bodyClass(classes, user), data: { term: { ...term, id: String(term._id), taxonomyLabel: taxonomyOf(tax)?.label ?? tax }, ...result } };
  }

  // A post type's archive.
  const variants = pathVariants(path);
  const type = schema().types.find((t) => t.hasArchive && t.archivePath && t.archivePath !== '/' && variants.includes(normalisePath(t.archivePath)));
  if (type) {
    const result = await list({ type: type.slug }, { page, perPage });
    return { status: 200, template: `archive-${type.slug}`, fallbacks: fallbacks(`archive-${type.slug}`), title: type.label, bodyClass: bodyClass(['archive', 'post-type-archive', `post-type-archive-${type.slug}`], user), data: { type: { slug: type.slug, label: type.label }, ...result } };
  }

  // An author's posts.
  const author = path.match(/^\/author\/([^/]+)\/?$/);
  if (author) {
    const result = await list({ authorSlug: author[1] }, { page, perPage });
    if (result.pagination.total) {
      return { status: 200, template: 'author', fallbacks: fallbacks('author'), title: result.items[0]?.authorName ?? author[1], bodyClass: bodyClass(['archive', 'author', `author-${author[1]}`], user), data: { author: { slug: author[1], name: result.items[0]?.authorName }, ...result } };
    }
  }

  // Date archives (/2024/, /2024/05/, /2024/05/21/).
  const date = path.match(/^\/(\d{4})(?:\/(\d{2}))?(?:\/(\d{2}))?\/?$/);
  if (date) {
    const [y, m, d] = [Number(date[1]), date[2] ? Number(date[2]) - 1 : null, date[3] ? Number(date[3]) : null];
    const from = new Date(Date.UTC(y, m ?? 0, d ?? 1));
    const to = d ? new Date(Date.UTC(y, m, d + 1)) : m !== null ? new Date(Date.UTC(y, m + 1, 1)) : new Date(Date.UTC(y + 1, 0, 1));
    const result = await list({ type: 'post', publishedAt: { $gte: from, $lt: to } }, { page, perPage });
    if (result.pagination.total) {
      return { status: 200, template: 'date', fallbacks: fallbacks('date'), title: date[0].replace(/\//g, ' ').trim(), bodyClass: bodyClass(['archive', 'date'], user), data: result };
    }
  }

  return pageNotFound(rawPath, user);
}
