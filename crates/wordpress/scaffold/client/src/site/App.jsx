import { Route, Routes } from 'react-router-dom';
import Resolver from './Resolver.jsx';
import { SiteProvider } from './SiteContext.jsx';

// Every address goes to the resolver, which asks the server which WordPress template it uses and
// loads that template's code on demand.
export default function App() {
  return (
    <SiteProvider>
      <Routes>
        <Route path="*" element={<Resolver />} />
      </Routes>
    </SiteProvider>
  );
}
