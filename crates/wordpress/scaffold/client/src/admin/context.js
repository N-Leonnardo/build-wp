import { createContext, useContext } from 'react';

// Who is signed in and what the site holds (schema.json plus settings), for every admin page.
export const AdminContext = createContext(null);
export const useAdmin = () => useContext(AdminContext);

const RANK = { member: 0, author: 1, editor: 2, admin: 3 };
export const can = (user, role) => (RANK[user?.role] ?? -1) >= RANK[role];
