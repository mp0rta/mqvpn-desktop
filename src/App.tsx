import { Banner, Header, TabBar } from './components';
import { useStore } from './store';
import { Home } from './screens/Home';
import { Paths } from './screens/Paths';
import { Setup } from './screens/Setup';
import { Settings } from './screens/Settings';
import { Stats } from './screens/Stats';

export function App() {
  const { state } = useStore();
  return (
    <div className="app">
      <Header />
      {!state.setupDone ? (
        <Setup />
      ) : (
        <>
          <div className="content">
            <Banner />
            {state.screen === 'home' && <Home />}
            {state.screen === 'paths' && <Paths />}
            {state.screen === 'stats' && <Stats />}
            {state.screen === 'settings' && <Settings />}
          </div>
          <TabBar />
        </>
      )}
    </div>
  );
}
