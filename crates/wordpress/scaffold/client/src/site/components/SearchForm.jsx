import { useNavigate } from 'react-router-dom';

export default function SearchForm() {
  const navigate = useNavigate();
  const submit = (e) => {
    e.preventDefault();
    const s = new FormData(e.currentTarget).get('s') ?? '';
    navigate(`/?s=${encodeURIComponent(String(s))}`);
  };
  return (
    <form role="search" className="search-form" onSubmit={submit}>
      <label>
        <span className="screen-reader-text">Search for:</span>
        <input type="search" className="search-field" placeholder="Search …" name="s" />
      </label>
      <button type="submit" className="search-submit">
        Search
      </button>
    </form>
  );
}
