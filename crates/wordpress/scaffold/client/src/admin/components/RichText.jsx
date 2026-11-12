import Image from '@tiptap/extension-image';
import Link from '@tiptap/extension-link';
import { EditorContent, useEditor } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { useEffect, useState } from 'react';
import MediaPicker from './MediaPicker.jsx';

// A rich-text editor (TipTap), with an HTML view for markup the toolbar doesn't cover.
export default function RichText({ value, onChange, compact = false }) {
  const [html, setHtml] = useState(false);
  const [picking, setPicking] = useState(false);
  const editor = useEditor({
    extensions: [StarterKit, Link.configure({ openOnClick: false, autolink: true }), Image],
    content: value ?? '',
    onUpdate: ({ editor: e }) => onChange(e.getHTML()),
  });

  // Follow changes made elsewhere (an item loaded after the editor started).
  useEffect(() => {
    if (editor && !editor.isFocused && value !== editor.getHTML()) editor.commands.setContent(value ?? '', false);
  }, [value, editor]);

  if (!editor) return null;
  const btn = (label, action, active) => (
    <button type="button" className={active ? 'is-active' : ''} onClick={action} disabled={html}>
      {label}
    </button>
  );
  const link = () => {
    const url = window.prompt('Link address', editor.getAttributes('link').href ?? 'https://');
    if (url === null) return;
    if (!url) editor.chain().focus().unsetLink().run();
    else if (/^(https?:|mailto:|tel:|\/)/i.test(url)) editor.chain().focus().extendMarkRange('link').setLink({ href: url }).run();
  };
  return (
    <div className={`adm-rich ${compact ? 'adm-rich-compact' : ''}`}>
      <div className="adm-rich-bar">
        {btn('B', () => editor.chain().focus().toggleBold().run(), editor.isActive('bold'))}
        {btn('I', () => editor.chain().focus().toggleItalic().run(), editor.isActive('italic'))}
        {!compact && btn('H2', () => editor.chain().focus().toggleHeading({ level: 2 }).run(), editor.isActive('heading', { level: 2 }))}
        {!compact && btn('H3', () => editor.chain().focus().toggleHeading({ level: 3 }).run(), editor.isActive('heading', { level: 3 }))}
        {btn('• List', () => editor.chain().focus().toggleBulletList().run(), editor.isActive('bulletList'))}
        {btn('1. List', () => editor.chain().focus().toggleOrderedList().run(), editor.isActive('orderedList'))}
        {btn('Quote', () => editor.chain().focus().toggleBlockquote().run(), editor.isActive('blockquote'))}
        {btn('Link', link, editor.isActive('link'))}
        {!compact && btn('Image', () => setPicking(true), false)}
        {btn('↶', () => editor.chain().focus().undo().run(), false)}
        {btn('↷', () => editor.chain().focus().redo().run(), false)}
        <button type="button" className={html ? 'is-active' : ''} onClick={() => setHtml(!html)}>
          HTML
        </button>
      </div>
      {html ? <textarea className="adm-rich-html" rows={compact ? 6 : 18} value={value ?? ''} onChange={(e) => onChange(e.target.value)} /> : <EditorContent editor={editor} className="adm-rich-body" />}
      {picking && (
        <MediaPicker
          open
          value={null}
          onClose={() => setPicking(false)}
          onChange={(m) => {
            setPicking(false);
            if (m) editor.chain().focus().setImage({ src: m.url, alt: m.alt ?? '' }).run();
          }}
        />
      )}
    </div>
  );
}
