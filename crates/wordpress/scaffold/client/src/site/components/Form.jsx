import { useEffect, useState } from 'react';
import { useLocation } from 'react-router-dom';
import { api } from '../../shared/api.js';

// A form from the original site (Contact Form 7, Gravity Forms…), submitted to this site's API.
// Rebuild its markup to match the original's classes when it shows; the fields and validation
// come from the server.
export default function Form({ formKey, className = 'bwp-form' }) {
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState({});
  const [message, setMessage] = useState('');
  const [sending, setSending] = useState(false);
  const { pathname } = useLocation();

  useEffect(() => {
    if (formKey) api(`/api/forms/${encodeURIComponent(formKey)}`).then(setForm).catch(() => setForm(null));
  }, [formKey]);

  if (!form) return null;

  const submit = async (e) => {
    e.preventDefault();
    const fd = new FormData(e.currentTarget);
    const data = {};
    for (const f of form.fields) {
      if (f.type === 'checkbox') data[f.name] = fd.getAll(f.name);
      else if (f.type === 'acceptance') data[f.name] = fd.get(f.name) ? 'true' : '';
      else data[f.name] = fd.get(f.name) ?? '';
    }
    setSending(true);
    setErrors({});
    setMessage('');
    try {
      const r = await api(`/api/forms/${encodeURIComponent(form.key)}/submit`, { method: 'POST', body: { data, page: pathname, _bwp_hp: fd.get('_bwp_hp') ?? '' } });
      setMessage(r.message);
      e.target.reset();
    } catch (err) {
      setErrors(err.body?.fields ?? {});
      setMessage(err.message);
    } finally {
      setSending(false);
    }
  };

  return (
    <form className={className} onSubmit={submit} noValidate>
      {form.fields.map((f) => (
        <p key={f.name} className={`bwp-field bwp-field-${f.type}`}>
          <Field field={f} />
          {errors[f.name] && (
            <span className="bwp-field-error" role="alert">
              {errors[f.name]}
            </span>
          )}
        </p>
      ))}
      <input type="text" name="_bwp_hp" tabIndex={-1} autoComplete="off" aria-hidden="true" style={{ position: 'absolute', left: '-9999px' }} />
      <p>
        <button type="submit" disabled={sending}>
          {sending ? 'Sending…' : 'Submit'}
        </button>
      </p>
      {message && (
        <div className="bwp-form-response" role="status">
          {message}
        </div>
      )}
    </form>
  );
}

function Field({ field: f }) {
  const label = `${f.label || f.name}${f.required ? ' *' : ''}`;
  const common = { name: f.name, required: f.required, id: `bwp-${f.name}` };
  if (f.type === 'textarea')
    return (
      <label>
        {label}
        <textarea {...common} rows={6} />
      </label>
    );
  if (f.type === 'select')
    return (
      <label>
        {label}
        <select {...common} defaultValue="">
          <option value="">—</option>
          {f.options.map((o) => (
            <option key={o}>{o}</option>
          ))}
        </select>
      </label>
    );
  if (f.type === 'radio' || f.type === 'checkbox')
    return (
      <fieldset>
        <legend>{label}</legend>
        {f.options.map((o) => (
          <label key={o}>
            <input type={f.type} name={f.name} value={o} /> {o}
          </label>
        ))}
      </fieldset>
    );
  if (f.type === 'acceptance')
    return (
      <label>
        <input type="checkbox" {...common} value="true" /> {label}
      </label>
    );
  const type = ['email', 'tel', 'url', 'number', 'date'].includes(f.type) ? f.type : 'text';
  return (
    <label>
      {label}
      <input type={type} {...common} />
    </label>
  );
}
