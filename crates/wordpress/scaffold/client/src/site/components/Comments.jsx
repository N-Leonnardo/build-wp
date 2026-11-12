import { useState } from 'react';
import { api } from '../../shared/api.js';
import Html from './Html.jsx';
import { useSite } from '../SiteContext.jsx';

// Approved comments, and a form for a new one (held for approval unless staff wrote it).
export default function Comments({ post }) {
  const { user } = useSite();
  const [note, setNote] = useState('');
  const [replyTo, setReplyTo] = useState(null);
  const comments = post.comments ?? [];
  const children = (parent) => comments.filter((c) => String(c.parent ?? '') === String(parent ?? ''));

  const submit = async (e) => {
    e.preventDefault();
    const f = new FormData(e.currentTarget);
    try {
      const r = await api('/api/comments', {
        method: 'POST',
        body: { post: post.id, parent: replyTo, content: f.get('comment'), ...(user ? {} : { authorName: f.get('author'), authorEmail: f.get('email'), authorUrl: f.get('url') || '' }) },
      });
      setNote(r.status === 'approved' ? 'Your comment was published. Reload to see it.' : 'Thanks! Your comment is awaiting moderation.');
      e.target.reset();
      setReplyTo(null);
    } catch (err) {
      setNote(err.message);
    }
  };

  const Thread = ({ parent }) => (
    <ol className={parent ? 'children' : 'comment-list'}>
      {children(parent).map((c) => (
        <li key={c._id} id={`comment-${c._id}`} className="comment">
          <article className="comment-body">
            <footer className="comment-meta">
              <b className="fn">{c.authorUrl ? <a href={c.authorUrl} rel="external nofollow ugc noopener">{c.authorName}</a> : c.authorName}</b>
              <time dateTime={c.createdAt}> {new Date(c.createdAt).toLocaleDateString()}</time>
            </footer>
            <Html className="comment-content" html={c.content} />
            {post.commentStatus === 'open' && (
              <button type="button" className="comment-reply-link" onClick={() => setReplyTo(c._id)}>
                Reply
              </button>
            )}
          </article>
          {children(c._id).length > 0 && <Thread parent={c._id} />}
        </li>
      ))}
    </ol>
  );

  return (
    <section id="comments" className="comments-area">
      {comments.length > 0 && (
        <>
          <h2 className="comments-title">
            {comments.length} {comments.length === 1 ? 'comment' : 'comments'}
          </h2>
          <Thread parent={null} />
        </>
      )}
      {post.commentStatus === 'open' && (
        <div id="respond" className="comment-respond">
          <h3 className="comment-reply-title">
            {replyTo ? 'Reply' : 'Leave a Reply'} {replyTo && <button type="button" onClick={() => setReplyTo(null)}>Cancel reply</button>}
          </h3>
          <form className="comment-form" onSubmit={submit}>
            <p className="comment-form-comment">
              <label htmlFor="comment">Comment *</label>
              <textarea id="comment" name="comment" rows={8} required minLength={2} maxLength={5000} />
            </p>
            {!user && (
              <>
                <p className="comment-form-author">
                  <label htmlFor="author">Name *</label>
                  <input id="author" name="author" required maxLength={100} autoComplete="name" />
                </p>
                <p className="comment-form-email">
                  <label htmlFor="email">Email *</label>
                  <input id="email" name="email" type="email" required maxLength={200} autoComplete="email" />
                </p>
                <p className="comment-form-url">
                  <label htmlFor="url">Website</label>
                  <input id="url" name="url" type="url" maxLength={300} autoComplete="url" />
                </p>
              </>
            )}
            <p className="form-submit">
              <button type="submit" className="submit">
                Post Comment
              </button>
            </p>
            {note && <p role="status">{note}</p>}
          </form>
        </div>
      )}
    </section>
  );
}
