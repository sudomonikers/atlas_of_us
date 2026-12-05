import { logout, useSession, ATLAS } from './api';
import { navigate, usePath } from './router';
import Organizations from './organization/organizations';
import OrganizationPage from './organization/organization_page';
import Approvals from './admin/approvals';
import './app.css';

//the page for the url: an organization's account at /organization/<id>, approving organizations at /admin, and the
//data API with the person's organizations everywhere else
function Page({ path }: { path: string }) {
  if (path.startsWith('/organization/')) {
    const id = decodeURIComponent(path.slice('/organization/'.length));
    if (id) return <OrganizationPage key={id} id={id} />;
  }
  if (path.startsWith('/admin')) return <Approvals />;
  return <Organizations />;
}

function App() {
  const path = usePath();
  const session = useSession();
  const admin = session.status === 'authenticated' && session.person.admin;

  return (
    <div className="shell">
      <header className="topbar">
        <div className="topbar-inner">
          <a
            className="brand"
            href="/"
            onClick={(e) => {
              e.preventDefault();
              navigate('/');
            }}
          >
            Atlas Of Us <span className="brand-tag">Data</span>
          </a>
          <nav className="topnav" aria-label="Main">
            <a
              href="/"
              aria-current={!path.startsWith('/admin') ? 'page' : undefined}
              onClick={(e) => {
                e.preventDefault();
                navigate('/');
              }}
            >
              Data API
            </a>
            {admin && (
              <a
                href="/admin"
                aria-current={path.startsWith('/admin') ? 'page' : undefined}
                onClick={(e) => {
                  e.preventDefault();
                  navigate('/admin');
                }}
              >
                Approvals
              </a>
            )}
          </nav>
          <div className="account">
            {session.status === 'authenticated' && (
              <>
                <span className="account-name">{session.person.first_name}</span>
                <button className="button-quiet" onClick={logout}>
                  Log out
                </button>
              </>
            )}
          </div>
        </div>
      </header>

      <main className="main">
        <Page path={path} />
      </main>

      <footer className="footer">
        <p>
          <a href={ATLAS}>atlas-of-us.com</a>
        </p>
      </footer>
    </div>
  );
}

export default App;
