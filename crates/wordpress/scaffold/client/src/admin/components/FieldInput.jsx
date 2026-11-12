import MediaPicker from './MediaPicker.jsx';
import RichText from './RichText.jsx';

// One custom field, by its type in schema.json (text, textarea, richtext, number, email, url,
// image, gallery, file, select, checkbox, radio, boolean, date, color, link, relation, repeater,
// group, json).
export default function FieldInput({ field, value, onChange }) {
  const label = `${field.label || field.name}${field.required ? ' *' : ''}`;
  const options = field.options ?? [];
  switch (field.type) {
    case 'textarea':
      return (
        <label>
          {label}
          <textarea rows={4} value={value ?? ''} onChange={(e) => onChange(e.target.value)} />
        </label>
      );
    case 'richtext':
      return (
        <div className="adm-field">
          <span>{label}</span>
          <RichText value={value ?? ''} onChange={onChange} compact />
        </div>
      );
    case 'number':
      return (
        <label>
          {label}
          <input type="number" step="any" value={value ?? ''} onChange={(e) => onChange(e.target.value === '' ? null : Number(e.target.value))} />
        </label>
      );
    case 'email':
    case 'url':
    case 'date':
    case 'color':
      return (
        <label>
          {label}
          <input type={field.type} value={value ?? ''} onChange={(e) => onChange(e.target.value)} />
        </label>
      );
    case 'boolean':
      return (
        <label className="adm-check">
          <input type="checkbox" checked={Boolean(value) && value !== '0'} onChange={(e) => onChange(e.target.checked)} /> {label}
        </label>
      );
    case 'select':
    case 'radio':
      return (
        <label>
          {label}
          <select value={value ?? ''} onChange={(e) => onChange(e.target.value)}>
            <option value="">—</option>
            {options.map((o) => (
              <option key={o}>{o}</option>
            ))}
          </select>
        </label>
      );
    case 'checkbox': {
      const list = Array.isArray(value) ? value : [];
      return (
        <fieldset>
          <legend>{label}</legend>
          {options.map((o) => (
            <label key={o} className="adm-check">
              <input type="checkbox" checked={list.includes(o)} onChange={(e) => onChange(e.target.checked ? [...list, o] : list.filter((x) => x !== o))} /> {o}
            </label>
          ))}
        </fieldset>
      );
    }
    case 'image':
    case 'file':
      return (
        <div className="adm-field">
          <span>{label}</span>
          <MediaPicker value={value && typeof value === 'object' ? value : value ? { url: String(value) } : null} onChange={(m) => onChange(m ? { _id: m._id, url: m.url, alt: m.alt, width: m.width, height: m.height } : null)} />
        </div>
      );
    case 'gallery': {
      const list = Array.isArray(value) ? value : [];
      return (
        <div className="adm-field">
          <span>{label}</span>
          <div className="adm-gallery">
            {list.map((m, i) => (
              <div key={`${i}-${m?.url ?? m}`} className="adm-thumb">
                {m?.url ? <img src={m.url} alt="" /> : <code>{String(m)}</code>}
                <button type="button" onClick={() => onChange(list.filter((_, j) => j !== i))}>
                  ×
                </button>
              </div>
            ))}
          </div>
          <MediaPicker value={null} label="Add an image" onChange={(m) => m && onChange([...list, { _id: m._id, url: m.url, alt: m.alt }])} />
        </div>
      );
    }
    case 'link': {
      const v = value && typeof value === 'object' ? value : { url: value ?? '', title: '', target: '' };
      return (
        <fieldset>
          <legend>{label}</legend>
          <input placeholder="Address" value={v.url ?? ''} onChange={(e) => onChange({ ...v, url: e.target.value })} />
          <input placeholder="Text" value={v.title ?? ''} onChange={(e) => onChange({ ...v, title: e.target.value })} />
          <label className="adm-check">
            <input type="checkbox" checked={v.target === '_blank'} onChange={(e) => onChange({ ...v, target: e.target.checked ? '_blank' : '' })} /> Open in a new tab
          </label>
        </fieldset>
      );
    }
    case 'repeater': {
      const rows = Array.isArray(value) ? value : [];
      return (
        <fieldset className="adm-repeater">
          <legend>{label}</legend>
          {rows.map((row, i) => (
            <div key={i} className="adm-card">
              {(field.fields ?? []).map((sub) => (
                <FieldInput key={sub.name} field={sub} value={row?.[sub.name]} onChange={(v) => onChange(rows.map((r, j) => (j === i ? { ...r, [sub.name]: v } : r)))} />
              ))}
              <button type="button" className="adm-link adm-danger" onClick={() => onChange(rows.filter((_, j) => j !== i))}>
                Remove row
              </button>
            </div>
          ))}
          <button type="button" onClick={() => onChange([...rows, {}])}>
            Add row
          </button>
        </fieldset>
      );
    }
    case 'group': {
      const v = value && typeof value === 'object' ? value : {};
      return (
        <fieldset>
          <legend>{label}</legend>
          {(field.fields ?? []).map((sub) => (
            <FieldInput key={sub.name} field={sub} value={v[sub.name]} onChange={(x) => onChange({ ...v, [sub.name]: x })} />
          ))}
        </fieldset>
      );
    }
    case 'relation':
    case 'json':
      return <JsonField label={label} value={value} onChange={onChange} />;
    default:
      return (
        <label>
          {label}
          <input value={typeof value === 'object' && value !== null ? JSON.stringify(value) : (value ?? '')} onChange={(e) => onChange(e.target.value)} />
        </label>
      );
  }
}

function JsonField({ label, value, onChange }) {
  const text = value === undefined ? '' : JSON.stringify(value, null, 2);
  return (
    <label>
      {label} <small>(JSON)</small>
      <textarea
        rows={5}
        defaultValue={text}
        onBlur={(e) => {
          try {
            onChange(e.target.value.trim() ? JSON.parse(e.target.value) : null);
            e.target.setCustomValidity('');
          } catch {
            e.target.setCustomValidity('This isn’t valid JSON.');
            e.target.reportValidity();
          }
        }}
      />
    </label>
  );
}
