import Archive from './Archive.jsx';
import Single from './Single.jsx';

// The last fallback: a list when there are items, else the one item.
export default function Index(props) {
  return props.data?.items ? <Archive {...props} /> : <Single {...props} />;
}
