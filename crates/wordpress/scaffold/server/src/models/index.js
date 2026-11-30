// The MongoDB models. `wpId` keeps each imported item's WordPress id, so the seed can be run again
// without duplicating anything.
import mongoose from 'mongoose';

const { Schema, model } = mongoose;
const ObjectId = Schema.Types.ObjectId;

const contentSchema = new Schema(
  {
    wpId: { type: Number, index: true },
    type: { type: String, required: true, index: true },
    title: { type: String, default: '' },
    // Canonical source title and lossless import provenance; never infer title from ACF headings.
    postTitle: { type: String, default: '' },
    titleMap: { type: Schema.Types.Mixed, default: {} },
    importMeta: { type: Schema.Types.Mixed, default: {} },
    slug: { type: String, default: '', index: true },
    status: { type: String, enum: ['publish', 'draft', 'pending', 'private', 'future', 'trash'], default: 'draft', index: true },
    // Rendered HTML, sanitised on save.
    content: { type: String, default: '' },
    excerpt: { type: String, default: '' },
    // The address, as on the original site (/about/, /2024/05/hello/, /product/shoes/).
    path: { type: String, index: true },
    parent: { type: ObjectId, ref: 'Content', default: null },
    menuOrder: { type: Number, default: 0 },
    // A page template key (`landing`), '' for the default.
    template: { type: String, default: '' },
    // Custom fields (ACF-like) and a page template's editable fields.
    fields: { type: Schema.Types.Mixed, default: {} },
    featuredMedia: { type: ObjectId, ref: 'Media', default: null },
    terms: [{ type: ObjectId, ref: 'Term', index: true }],
    author: { type: ObjectId, ref: 'User', default: null },
    authorName: { type: String, default: '' },
    authorSlug: { type: String, default: '', index: true },
    commentStatus: { type: String, enum: ['open', 'closed'], default: 'closed' },
    visibility: { type: String, enum: ['public', 'members'], default: 'public' },
    publishedAt: { type: Date, default: null, index: true },
    seo: { title: String, description: String },
    builder: { type: String, default: '' },
  },
  { timestamps: true, minimize: false },
);
contentSchema.index({ type: 1, wpId: 1 }, { unique: true, partialFilterExpression: { wpId: { $type: 'number' } } });
contentSchema.index({ title: 'text', content: 'text', excerpt: 'text' }, { weights: { title: 5, excerpt: 2, content: 1 } });

const termSchema = new Schema(
  {
    wpId: { type: Number },
    taxonomy: { type: String, required: true, index: true },
    name: { type: String, required: true },
    slug: { type: String, required: true },
    description: { type: String, default: '' },
    parent: { type: ObjectId, ref: 'Term', default: null },
    path: { type: String, index: true },
    fields: { type: Schema.Types.Mixed, default: {} },
  },
  { timestamps: true },
);
termSchema.index({ taxonomy: 1, slug: 1 }, { unique: true });
termSchema.index({ taxonomy: 1, wpId: 1 }, { unique: true, partialFilterExpression: { wpId: { $type: 'number' } } });

const mediaSchema = new Schema(
  {
    wpId: { type: Number, index: { unique: true, partialFilterExpression: { wpId: { $type: 'number' } } } },
    // The address it's served at (/wp-content/uploads/2024/05/photo.jpg).
    url: { type: String, required: true },
    filename: { type: String, default: '' },
    mimeType: { type: String, default: '' },
    size: { type: Number, default: 0 },
    width: Number,
    height: Number,
    alt: { type: String, default: '' },
    title: { type: String, default: '' },
    caption: { type: String, default: '' },
    sizes: { type: Schema.Types.Mixed, default: {} },
    uploadedBy: { type: ObjectId, ref: 'User', default: null },
  },
  { timestamps: true },
);

const menuItemSchema = new Schema(
  {
    wpId: Number,
    title: { type: String, default: '' },
    url: { type: String, default: '/' },
    target: { type: String, default: '' },
    classes: { type: [String], default: [] },
    parent: { type: Number, default: 0 },
    order: { type: Number, default: 0 },
    objectType: { type: String, default: '' },
    objectId: { type: Number, default: 0 },
  },
  { _id: false },
);

const menuSchema = new Schema(
  {
    wpId: { type: Number, index: true },
    name: { type: String, required: true },
    slug: { type: String, default: '' },
    locations: { type: [String], default: [] },
    items: { type: [menuItemSchema], default: [] },
  },
  { timestamps: true },
);

const userSchema = new Schema(
  {
    email: { type: String, required: true, unique: true, lowercase: true, trim: true },
    name: { type: String, required: true, trim: true },
    passwordHash: { type: String, required: true },
    role: { type: String, enum: ['admin', 'editor', 'author', 'member'], default: 'member' },
    status: { type: String, enum: ['active', 'disabled'], default: 'active' },
    tokenVersion: { type: Number, default: 0 },
    lastLoginAt: Date,
  },
  { timestamps: true },
);
userSchema.set('toJSON', {
  transform: (_doc, ret) => {
    delete ret.passwordHash;
    delete ret.tokenVersion;
    return ret;
  },
});

const settingSchema = new Schema({ key: { type: String, required: true, unique: true }, value: Schema.Types.Mixed }, { timestamps: true });

const commentSchema = new Schema(
  {
    wpId: { type: Number, index: true },
    post: { type: ObjectId, ref: 'Content', required: true, index: true },
    parent: { type: ObjectId, ref: 'Comment', default: null },
    authorName: { type: String, required: true },
    authorEmail: { type: String, default: '' },
    authorUrl: { type: String, default: '' },
    user: { type: ObjectId, ref: 'User', default: null },
    content: { type: String, required: true },
    status: { type: String, enum: ['approved', 'pending', 'spam', 'trash'], default: 'pending', index: true },
  },
  { timestamps: true },
);

const formFieldSchema = new Schema(
  {
    name: { type: String, required: true },
    type: { type: String, default: 'text' },
    label: { type: String, default: '' },
    required: { type: Boolean, default: false },
    options: { type: [String], default: [] },
  },
  { _id: false },
);

const formSchema = new Schema(
  {
    wpId: { type: Number, index: true },
    key: { type: String, required: true, unique: true },
    title: { type: String, default: '' },
    plugin: { type: String, default: '' },
    fields: { type: [formFieldSchema], default: [] },
    successMessage: { type: String, default: 'Thank you for your message. It has been sent.' },
  },
  { timestamps: true },
);

const submissionSchema = new Schema(
  {
    form: { type: ObjectId, ref: 'Form', required: true, index: true },
    data: { type: Schema.Types.Mixed, default: {} },
    page: { type: String, default: '' },
    read: { type: Boolean, default: false, index: true },
  },
  { timestamps: true },
);

export const Content = model('Content', contentSchema);
export const Term = model('Term', termSchema);
export const Media = model('Media', mediaSchema);
export const Menu = model('Menu', menuSchema);
export const User = model('User', userSchema);
export const Setting = model('Setting', settingSchema);
export const Comment = model('Comment', commentSchema);
export const Form = model('Form', formSchema);
export const Submission = model('Submission', submissionSchema);
