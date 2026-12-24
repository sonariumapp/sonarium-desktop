// Example headless Sonarium community plugin.
// No DOM, no React, no fetch: the host renders the returned UI document and
// performs I/O after checking the manifest's capability grants.
globalThis.sonarium = {
  handle(request) {
    if (request.method === 'ui.render') {
      return {
        version: 1,
        title: 'Community Archive Search',
        description: 'Search archive.org without leaving Sonarium.',
        body: [
          { type: 'status', id: 'status', text: 'Ready', tone: 'neutral' },
          {
            type: 'section',
            title: 'Search',
            children: [
              {
                type: 'input',
                id: 'query',
                label: 'Artist or album',
                input: 'text',
                value: '',
                placeholder: 'Sun Ra',
              },
              {
                type: 'button',
                id: 'search',
                label: 'Search',
                action: 'archive.search',
                kind: 'primary',
              },
            ],
          },
          {
            type: 'list',
            id: 'results',
            empty_text: 'No results yet',
            items: [],
          },
        ],
      };
    }
    if (request.method === 'ui.action') {
      const event = request.params || {};
      const values = event.values || {};
      if (event.action === 'archive.search') {
        const query = String(values.query || '').trim();
        const status = query
          ? {
              type: 'status',
              id: 'status',
              text: 'Searching for ' + query + '…',
              tone: 'info',
            }
          : {
              type: 'status',
              id: 'status',
              text: 'Enter a search term',
              tone: 'error',
            };
        return {
          document: {
            version: 1,
            title: 'Community Archive Search',
            body: [
              status,
              {
                type: 'section',
                title: 'Search',
                children: [
                  {
                    type: 'input',
                    id: 'query',
                    label: 'Artist or album',
                    input: 'text',
                    value: query,
                    placeholder: 'Sun Ra',
                  },
                  {
                    type: 'button',
                    id: 'search',
                    label: 'Search',
                    action: 'archive.search',
                    kind: 'primary',
                  },
                ],
              },
              {
                type: 'list',
                id: 'results',
                empty_text: 'No results yet',
                items: [],
              },
            ],
          },
        };
      }
    }
    return { error: 'unknown method' };
  },
};
