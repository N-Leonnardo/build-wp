import { useCallback, useEffect, useState } from 'react';
import { api } from '../../shared/api.js';
import { useAdmin } from '../context.js';
import Dialog from '../components/Dialog.jsx';
import Icon from '../components/Icon.jsx';

const ROLES = ['admin', 'editor', 'author', 'member'];
const HELP = { admin: 'Full access, including users and site settings.', editor: 'Manage all content, taxonomies, comments, and form submissions.', author: 'Create and manage their own non-page content and use media.', member: 'Member-only public content. No access to this workspace.' };
const failure = (err) => err.body?.details?.map((d) => d.message).join(' ') || err.message;

export default function Users() {
  const { user: me, reload } = useAdmin();
  const [items, setItems] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [search, setSearch] = useState('');
  const [role, setRole] = useState('');
  const [status, setStatus] = useState('');
  const [dialog, setDialog] = useState(null);
  const [busy, setBusy] = useState(false);
  const [dialogError, setDialogError] = useState('');
  const [selectedRole, setSelectedRole] = useState('editor');
  const [confirm, setConfirm] = useState('');
  const load = useCallback(async () => {
    setLoading(true); setError('');
    try { setItems((await api('/api/admin/users')).items); }
    catch (err) { setError(failure(err)); }
    finally { setLoading(false); }
  }, []);
  useEffect(() => { load(); }, [load]);
  const open = (mode, user = null) => {
    setNotice(''); setDialogError(''); setConfirm(''); setSelectedRole(user?.role ?? 'editor'); setDialog({ mode, user });
  };
  const close = () => { if (!busy) { setDialog(null); setDialogError(''); } };
  const submit = async (e) => {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const { mode, user } = dialog;
    setBusy(true); setDialogError('');
    const password = form.get('password');
    try {
      if (mode === 'delete') {
        if (confirm !== user.email) throw new Error('Type the account email address to confirm deletion.');
        await api(`/api/admin/users/${user._id}`, { method: 'DELETE' });
      } else {
        if ((mode === 'password' || mode === 'create') && password !== form.get('confirmPassword')) throw new Error('The passwords do not match.');
        const body = mode === 'password' ? { password } : { name: form.get('name'), email: form.get('email'), role: form.get('role'), status: form.get('status') ?? 'active', ...(mode === 'create' ? { password } : {}) };
        await api(mode === 'create' ? '/api/admin/users' : `/api/admin/users/${user._id}`, { method: mode === 'create' ? 'POST' : 'PUT', body });
      }
      // Discard password-bearing DOM immediately; never persist passwords or copy them to notices.
      setDialog(null);
      setNotice(({ create: 'User created. Share their credentials through a secure channel.', edit: 'Account updated.', password: 'Password changed. All existing sessions for this account have been revoked.', delete: 'User deleted. Their authored content has been retained.' })[mode]);
      if (user?._id === me.id && (mode === 'password' || (mode === 'edit' && form.get('email')?.trim().toLowerCase() !== me.email))) { await reload(); return; }
      await load();
      if (user?._id === me.id) await reload();
    } catch (err) { setDialogError(failure(err)); }
    finally { setBusy(false); }
  };
  const filtered = items.filter((u) => `${u.name} ${u.email}`.toLowerCase().includes(search.toLowerCase()) && (!role || u.role === role) && (!status || u.status === status));
  const activeAdmins = items.filter((u) => u.role === 'admin' && u.status === 'active').length;
  const self = dialog?.user?._id === me.id;
  const last = dialog?.user?.role === 'admin' && dialog.user.status === 'active' && activeAdmins <= 1;
  return <>
    <div className="adm-head"><div><span className="adm-eyebrow">PEOPLE & PERMISSIONS</span><h1>Users & access</h1><p className="adm-muted">The right access for everyone who makes your site possible.</p></div><button type="button" className="adm-primary" onClick={() => open('create')}><Icon name="plus" />Add user</button></div>
    <div className="adm-card"><div className="adm-row"><span className="adm-action-icon"><Icon name="users" /></span><div><h2 style={{ margin: 0 }}>Your site team</h2><p className="adm-inline" style={{ margin: 0 }}>{loading ? 'Loading real accounts…' : `${items.length} accounts · ${activeAdmins} active administrators`}</p></div></div><p className="adm-note">Accounts are managed in this site's database, not WordPress. You cannot delete, disable, or demote yourself. The site must always retain an active administrator.</p></div>
    {notice && <p className="adm-ok" role="status">{notice}</p>}
    {error && <div className="adm-error" role="alert">{error} <button type="button" onClick={load}>Try again</button></div>}
    <div className="adm-toolbar"><input aria-label="Search users by name or email" type="search" placeholder="Search name or email…" value={search} onChange={(e) => setSearch(e.target.value)} /><select aria-label="Filter by role" value={role} onChange={(e) => setRole(e.target.value)}><option value="">All roles</option>{ROLES.map((r) => <option key={r}>{r}</option>)}</select><select aria-label="Filter by status" value={status} onChange={(e) => setStatus(e.target.value)}><option value="">All statuses</option><option>active</option><option>disabled</option></select></div>
    {loading ? <div className="adm-card adm-skeleton" role="status">Loading accounts…</div> : !error && <div className="adm-table-wrap"><table className="adm-table"><caption className="sr-only">Site accounts and access</caption><thead><tr><th scope="col">Person</th><th scope="col">Role</th><th scope="col">Status</th><th scope="col">Last sign in</th><th scope="col">Actions</th></tr></thead><tbody>{filtered.map((u) => {
      const protectedUser = u._id === me.id || (u.role === 'admin' && u.status === 'active' && activeAdmins <= 1);
      return <tr key={u._id}><td><div className="adm-row"><span className="adm-avatar" aria-hidden="true">{u.name.slice(0, 1).toUpperCase()}</span><div><strong>{u.name}</strong>{u._id === me.id && <span className="adm-badge">You</span>}<small>{u.email}</small></div></div></td><td><span className="adm-badge">{u.role}</span></td><td><span className={`adm-badge adm-${u.status}`}>{u.status}</span></td><td>{u.lastLoginAt ? new Date(u.lastLoginAt).toLocaleDateString() : 'Not yet'}</td><td><div className="adm-row"><button type="button" className="adm-link" aria-label={`Edit ${u.name}`} onClick={() => open('edit', u)}>Edit</button><button type="button" className="adm-link" aria-label={`Reset password for ${u.name}`} onClick={() => open('password', u)}>Reset password</button><button type="button" className="adm-link adm-danger" disabled={protectedUser} title={protectedUser ? 'Your account and the last active administrator cannot be deleted.' : 'Delete account'} aria-label={`Delete ${u.name}`} onClick={() => open('delete', u)}>Delete</button></div></td></tr>;
    })}</tbody></table>{filtered.length === 0 && <div className="adm-empty"><h2>No accounts match</h2><p>Try a different search or clear the role and status filters.</p></div>}</div>}
    {dialog && <Dialog title={({ create: 'Add a user', edit: 'Edit account', password: 'Reset password', delete: 'Delete this account?' })[dialog.mode]} onClose={close}>
      <form className="adm-form" onSubmit={submit} aria-busy={busy}>
        {dialog.mode === 'delete' ? <><p>This permanently removes <strong>{dialog.user.name}</strong> ({dialog.user.email}) and ends their access. Their content is kept. This cannot be undone.</p><label>Type {dialog.user.email} to confirm<input type="email" value={confirm} onChange={(e) => setConfirm(e.target.value)} required autoComplete="off" autoFocus /></label></> : <>
          {dialog.mode !== 'password' && <><label>Name<input name="name" required maxLength={100} defaultValue={dialog.user?.name ?? ''} autoComplete="name" autoFocus /></label><label>Email address<input name="email" required type="email" maxLength={200} defaultValue={dialog.user?.email ?? ''} autoComplete="email" /></label><label>Role<select name="role" value={selectedRole} disabled={self || last} onChange={(e) => setSelectedRole(e.target.value)}>{ROLES.map((r) => <option key={r}>{r}</option>)}</select>{(self || last) && <input type="hidden" name="role" value={selectedRole} />}</label><small className="adm-inline">{HELP[selectedRole]}</small><label>Status<select name="status" defaultValue={dialog.user?.status ?? 'active'} disabled={self || last}><option>active</option><option>disabled</option></select>{(self || last) && <input type="hidden" name="status" value="active" />}</label>{(self || last) && <p className="adm-note">{self ? 'Your own role and active status are protected.' : 'This is the last active administrator. Add another before changing their access.'}</p>}</>}
          {(dialog.mode === 'create' || dialog.mode === 'password') && <><p className="adm-inline">Use 12–200 characters. Share the password securely; no reset email is sent.{dialog.mode === 'password' && ' Existing sessions will be revoked.'}{self && ' You will need to sign in again.'}</p><label>New password<input type="password" name="password" required minLength={12} maxLength={200} autoComplete="new-password" autoFocus={dialog.mode === 'password'} /></label><label>Confirm password<input type="password" name="confirmPassword" required minLength={12} maxLength={200} autoComplete="new-password" /></label></>}
        </>}
        {dialogError && <p className="adm-error" role="alert">{dialogError}</p>}
        <div className="adm-row"><button type="submit" className={dialog.mode === 'delete' ? 'adm-danger' : 'adm-primary'} disabled={busy || (dialog.mode === 'delete' && confirm !== dialog.user.email)}>{busy ? 'Saving…' : ({ create: 'Create user', edit: 'Save changes', password: 'Change password', delete: 'Permanently delete' })[dialog.mode]}</button><button type="button" onClick={close} disabled={busy}>Cancel</button></div>
      </form>
    </Dialog>}
  </>;
}
